mod agent;
mod auto_policy;
mod cli;
mod context;
mod doctor;
mod evaluation;
mod heldout;
#[cfg(feature = "mcp")]
mod mcp;
mod preset;
mod prompt_review;
mod router;
mod slm;
#[cfg(feature = "tui")]
mod tui;

use cli::{Action, Options};
use std::io::Read;
use std::process::ExitCode;

fn main() -> ExitCode {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let parsed = if arguments.is_empty() && cfg!(feature = "tui") {
        Ok(Action::Tui(Options::default()))
    } else {
        cli::parse(arguments)
    };
    let action = match parsed {
        Ok(action) => action,
        Err(message) => {
            eprintln!("preagent: {message}");
            eprintln!("Run 'preagent --help' for usage.");
            return ExitCode::from(2);
        }
    };

    match action {
        Action::Help(topic) => {
            println!("{}", cli::help(topic.as_deref()));
            ExitCode::SUCCESS
        }
        Action::Quickstart => {
            println!("{}", cli::QUICKSTART);
            ExitCode::SUCCESS
        }
        Action::Version => {
            println!("preagent {}", env!("CARGO_PKG_VERSION"));
            ExitCode::SUCCESS
        }
        Action::Tui(options) => run_tui(options),
        Action::Mcp => run_mcp(),
        Action::Delegates { policy, output } => {
            match auto_policy::Policy::load(&policy).and_then(|p| p.export(output.as_deref())) {
                Ok(text) => {
                    println!("{text}");
                    ExitCode::SUCCESS
                }
                Err(error) => {
                    eprintln!("preagent: {error}");
                    ExitCode::from(2)
                }
            }
        }
        Action::Resume {
            agent,
            mode,
            dry_run,
        } => match agent::resume_invocation(agent, mode) {
            Ok(invocation) if dry_run => {
                println!("Agent arguments: {}", invocation.display());
                println!("No agent was started. No session data was read.");
                ExitCode::SUCCESS
            }
            Ok(invocation) => {
                eprintln!("preagent: opening native session; the agent controls provider, cost and permissions");
                execute(invocation)
            }
            Err(error) => {
                eprintln!("preagent: {error}");
                ExitCode::from(2)
            }
        },
        Action::Route(options) => {
            let options = match resolve_prompt(options) {
                Ok(options) => options,
                Err(error) => {
                    eprintln!("preagent: {error}");
                    return ExitCode::from(2);
                }
            };
            let ctx = context::discover(!options.no_git);
            let decision = router::classify(&options.prompt, &ctx);
            let mut status = "not_requested";
            let mut suggested = None;
            let mut fallback = None;
            if let Some(model) = options.slm.as_deref() {
                if options.slm_always || decision.uncertain {
                    let timeout = std::time::Duration::from_secs(
                        options
                            .slm_timeout_secs
                            .unwrap_or(slm::DEFAULT_INFERENCE_TIMEOUT_SECS),
                    );
                    match slm::classify_with_timeout(&options.prompt, model, timeout) {
                        Ok(tier) => {
                            suggested = Some(tier);
                            status = "evaluated";
                        }
                        Err(error) => {
                            fallback = Some(error);
                            status = "unavailable";
                        }
                    }
                } else {
                    status = "skipped_confident_rules";
                }
            }
            let recommended = suggested
                .map(|tier| slm::safer_tier(decision.tier, tier))
                .unwrap_or(decision.tier);
            if options.json {
                let baseline = decision.to_json();
                let prefix = baseline.strip_suffix('}').expect("JSON object");
                let slm_tier = suggested
                    .map(|tier| format!("\"{}\"", tier.as_str()))
                    .unwrap_or_else(|| "null".to_string());
                let slm_error = fallback
                    .as_deref()
                    .map(slm::json_quote)
                    .unwrap_or_else(|| "null".to_string());
                let investigation_hint = decision
                    .investigation_hint
                    .map(slm::json_quote)
                    .unwrap_or_else(|| "null".to_string());
                let review = if options.review {
                    format!(",\"prompt_review\":{}", prompt_review::json(&decision))
                } else {
                    String::new()
                };
                println!(
                    "{prefix},\"slm_status\":\"{status}\",\"slm_tier\":{slm_tier},\"slm_error\":{slm_error},\"recommended_tier\":\"{}\",\"investigation_hint\":{investigation_hint}{review}}}",
                    recommended.as_str()
                );
            } else {
                println!("{}", decision.to_text());
                if options.review {
                    println!("{}", prompt_review::text(&decision));
                }
                println!("SLM status: {status}");
                if status == "skipped_confident_rules" {
                    println!(
                        "SLM skipped because the rules did not flag uncertainty; use --slm-always to compare."
                    );
                }
                if let Some(tier) = suggested {
                    println!("SLM suggested: {} (advisory)", tier.as_str());
                }
                if let Some(message) = fallback {
                    println!("Local SLM fallback: {message}");
                }
                let recommendation_label = if decision.uncertain {
                    "provisional, not applied"
                } else {
                    "not applied"
                };
                println!(
                    "Recommended tier: {} ({recommendation_label})",
                    recommended.as_str()
                );
            }
            ExitCode::SUCCESS
        }
        Action::Auto {
            options,
            policy,
            session,
        } => match resolve_agent_prompt(options) {
            Ok(options) => run_auto(options, &policy, session.as_deref()),
            Err(error) => {
                eprintln!("preagent: {error}");
                ExitCode::from(2)
            }
        },
        Action::Run(options) => match resolve_agent_prompt(options) {
            Ok(options) => run(options),
            Err(error) => {
                eprintln!("preagent: {error}");
                ExitCode::from(2)
            }
        },
        Action::Heldout(command) => match heldout::run(command) {
            Ok(report) => {
                println!("{report}");
                ExitCode::SUCCESS
            }
            Err(message) => {
                eprintln!("preagent: heldout: {message}");
                ExitCode::FAILURE
            }
        },
        Action::Doctor { json, verbose } => {
            let results = doctor::check();
            if json {
                println!("{}", results.to_json());
            } else {
                println!("{}", results.to_text(verbose));
            }
            ExitCode::SUCCESS
        }
        Action::Models { json } => match slm::installed_models() {
            Ok(models) => {
                if json {
                    let entries = models
                        .iter()
                        .map(|name| slm::json_quote(name))
                        .collect::<Vec<_>>()
                        .join(",");
                    println!(
                        "{{\"provider\":\"ollama\",\"models\":[{entries}],\"model_count\":{},\"offline_execution_verified\":false}}",
                        models.len()
                    );
                } else {
                    println!(
                        "Ollama models registered on localhost ({}). Execution and capabilities not verified:",
                        models.len()
                    );
                    for name in &models {
                        println!("  {name}");
                    }
                }
                ExitCode::SUCCESS
            }
            Err(message) => {
                eprintln!("preagent: {message}");
                eprintln!(
                    "preagent: hint: run 'preagent doctor --verbose'; rules-only routing works without Ollama"
                );
                ExitCode::FAILURE
            }
        },
        Action::Eval { json } => match evaluation::evaluate_builtin() {
            Ok(report) => {
                if json {
                    println!("{}", report.to_json());
                } else {
                    println!("{}", report.to_text());
                }
                ExitCode::SUCCESS
            }
            Err(message) => {
                eprintln!("preagent: benchmark data invalid: {message}");
                ExitCode::FAILURE
            }
        },
    }
}

const MAX_PROMPT_BYTES: u64 = 1024 * 1024;

#[cfg(feature = "mcp")]
fn run_mcp() -> ExitCode {
    match mcp::serve(std::io::stdin().lock(), std::io::stdout().lock()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("preagent mcp: {error}");
            ExitCode::FAILURE
        }
    }
}
#[cfg(not(feature = "mcp"))]
fn run_mcp() -> ExitCode {
    eprintln!("preagent mcp: this build omits MCP; rebuild with --features mcp");
    ExitCode::FAILURE
}

#[cfg(feature = "tui")]
fn run_tui(options: Options) -> ExitCode {
    match tui::interact(options) {
        Ok(Some(options)) => run(options),
        Ok(None) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("preagent tui: {error}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(not(feature = "tui"))]
fn run_tui(_: Options) -> ExitCode {
    eprintln!("preagent tui: this build omits the terminal workspace; rebuild without '--no-default-features' to enable it");
    ExitCode::FAILURE
}

fn resolve_agent_prompt(options: Options) -> Result<Options, String> {
    let options = resolve_prompt(options)?;
    if options.prompt.contains('\0') {
        return Err("agent prompt contains a NUL byte and cannot be passed as an argument".into());
    }
    Ok(options)
}

fn resolve_prompt(mut options: Options) -> Result<Options, String> {
    if !options.stdin && options.prompt_file.is_none() {
        return Ok(options);
    }
    // File prompts leave the coding agent's interactive stdin untouched.
    let (source, origin): (Box<dyn Read>, &str) = if let Some(path) = &options.prompt_file {
        let file = std::fs::File::open(path)
            .map_err(|error| format!("cannot open prompt file '{path}': {error}"))?;
        (Box::new(file), "prompt file")
    } else {
        (Box::new(std::io::stdin()), "stdin prompt")
    };
    let mut bytes = Vec::new();
    source
        .take(MAX_PROMPT_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(|error| format!("cannot read {origin}: {error}"))?;
    if bytes.len() as u64 > MAX_PROMPT_BYTES {
        return Err(format!("{origin} exceeds 1 MiB limit"));
    }
    let prompt = String::from_utf8(bytes).map_err(|_| format!("{origin} must be valid UTF-8"))?;
    if prompt.trim().is_empty() {
        return Err(format!("a non-empty {origin} is required"));
    }
    options.prompt = prompt;
    Ok(options)
}

fn run_auto(mut options: Options, policy_file: &str, session: Option<&str>) -> ExitCode {
    let result = (|| {
        let policy = auto_policy::Policy::load(policy_file)?;
        let decision = router::classify(&options.prompt, &context::discover(!options.no_git));
        let (tier, chosen) = policy.select(&decision);
        options.agent = chosen.agent;
        options.model = chosen.model.clone();
        options.effort = chosen.effort.clone();
        let invocation = match session {
            Some(id) => agent::routed_resume_invocation(&options, id)?,
            None => agent::invocation(&options),
        };
        Ok::<_, String>((tier, decision, invocation))
    })();
    match result {
        Ok((tier, decision, invocation)) => {
            let message = if options.agent == cli::Agent::OpenCode {
                format!(
                    "Automatic policy: {} tier -> opencode model {} (explicit same-provider policy; new native session)",
                    tier.as_str(), options.model.as_deref().unwrap_or("default")
                )
            } else {
                format!("Automatic policy: {} tier -> {} model {} / effort {} (configured provider unchanged)",
                    tier.as_str(), options.agent.as_str(), options.model.as_deref().unwrap_or("default"),
                    options.effort.as_deref().unwrap_or("default"))
            };
            if options.dry_run {
                if options.json {
                    let optional = |value: Option<&str>| {
                        value.map(slm::json_quote).unwrap_or_else(|| "null".into())
                    };
                    // A machine caller only needs the validated selection. Avoid
                    // echoing the prompt, native arguments, session ID, or repo data.
                    println!(
                        "{{\"schema\":1,\"tier\":{},\"uncertain\":{},\"agent\":{},\"model\":{},\"effort\":{},\"mode\":{},\"launched\":false}}",
                        slm::json_quote(tier.as_str()),
                        decision.uncertain,
                        slm::json_quote(options.agent.as_str()),
                        optional(options.model.as_deref()),
                        optional(options.effort.as_deref()),
                        slm::json_quote(if session.is_some() { "resume" } else { "new" })
                    );
                } else {
                    println!("{}", decision.to_text());
                    println!("{message}");
                    println!("Agent arguments: {}", invocation.display());
                    println!("No agent was started. Original prompt is unchanged.");
                }
                ExitCode::SUCCESS
            } else {
                eprintln!("{message}");
                if decision.uncertain {
                    eprint!("{}", decision.review_guidance());
                }
                execute(invocation)
            }
        }
        Err(error) => {
            eprintln!("preagent: {error}");
            ExitCode::from(2)
        }
    }
}

fn run(options: Options) -> ExitCode {
    let ctx = context::discover(!options.no_git);
    let decision = router::classify(&options.prompt, &ctx);

    // No unverified model choice or prompt rewrite. Only user-specified
    // overrides are forwarded to Codex.
    let invocation = agent::invocation(&options);
    if options.dry_run {
        println!("{}", decision.to_text());
        println!("Agent arguments: {}", invocation.display());
        println!("No agent was started. Original prompt is unchanged.");
        return ExitCode::SUCCESS;
    }

    if decision.uncertain {
        eprint!("{}", decision.review_guidance());
    }
    eprintln!(
        "preagent: {} task, {} tier ({}); launching {} with unchanged prompt",
        decision.intent.as_str(),
        decision.tier.as_str(),
        decision.tier_label(),
        options.agent.as_str()
    );
    execute(invocation)
}

fn execute(invocation: agent::Invocation) -> ExitCode {
    match invocation.execute() {
        // Windows exit codes are 32 bits (including Ctrl+C's NTSTATUS).
        // ExitCode::from(u8) would silently turn native failures into code 1.
        Ok(code) => std::process::exit(code),
        Err(message) => {
            eprintln!("preagent: {message}");
            ExitCode::FAILURE
        }
    }
}
