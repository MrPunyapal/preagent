mod agent;
mod cli;
mod context;
mod doctor;
mod evaluation;
mod heldout;
mod router;
mod slm;

use cli::{Action, Options};
use std::io::Read;
use std::process::ExitCode;

fn main() -> ExitCode {
    let action = match cli::parse(std::env::args().skip(1)) {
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
                println!(
                    "{prefix},\"slm_status\":\"{status}\",\"slm_tier\":{slm_tier},\"slm_error\":{slm_error},\"recommended_tier\":\"{}\",\"investigation_hint\":{investigation_hint}}}",
                    recommended.as_str()
                );
            } else {
                println!("{}", decision.to_text());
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
        Action::Run(options) => match resolve_prompt(options) {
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
