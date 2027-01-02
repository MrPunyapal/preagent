#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Agent {
    #[default]
    Codex,
    Claude,
    OpenCode,
}

impl Agent {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Codex => "codex",
            Self::Claude => "claude",
            Self::OpenCode => "opencode",
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Options {
    pub prompt: String,
    pub agent: Agent,
    pub no_git: bool,
    pub stdin: bool,
    pub prompt_file: Option<String>,
    pub json: bool,
    pub dry_run: bool,
    pub oss: bool,
    pub local_provider: Option<String>,
    pub model: Option<String>,
    pub slm: Option<String>,
    pub slm_timeout_secs: Option<u64>,
    pub slm_always: bool,
    pub effort: Option<String>,
    pub review: bool,
}

#[derive(Debug, PartialEq, Eq)]
pub enum SessionMode {
    Picker,
    Last,
    Id(String),
}

#[derive(Debug, PartialEq, Eq)]
pub enum Action {
    Help(Option<String>),
    Quickstart,
    Tui(Options),
    Resume {
        agent: Agent,
        mode: SessionMode,
        dry_run: bool,
    },
    Auto {
        options: Options,
        policy: String,
        session: Option<String>,
    },
    Delegates {
        policy: String,
        output: Option<String>,
    },
    Version,
    Mcp,
    Route(Options),
    Run(Options),
    Eval {
        json: bool,
    },
    Doctor {
        json: bool,
        verbose: bool,
    },
    Models {
        json: bool,
    },
    Heldout(crate::heldout::Command),
}

pub const HELP: &str = "preagent - offline-first pre-agent for coding assistants

USAGE
    preagent
    preagent mcp
    preagent route [--json] [--review] [--no-git] [--slm MODEL] [--slm-timeout SECONDS]
                   [--slm-always] [--stdin|--prompt-file PATH] [<prompt>]
    preagent run [--agent codex|claude|opencode] [--dry-run] [--oss]
                 [--local-provider ollama|lmstudio] [--model NAME]
                 [--effort LEVEL] [--no-git] [--stdin|--prompt-file PATH] [<prompt>]
    preagent eval [--json]
    preagent doctor [--json|--verbose]
    preagent models [--json]
    preagent quickstart
    preagent tui [--no-git] [--preset FILE]
    preagent resume [--agent codex|claude] [--last|--session ID] [--dry-run]
    preagent auto --policy FILE [--session ID] [--dry-run] [--json] [--no-git] [--stdin|--prompt-file PATH] [<prompt>]
    preagent delegates --policy FILE [--output NEW_DIRECTORY]
    preagent help [command]
    preagent heldout list [--json]
    preagent heldout route [--json] [--slm INSTALLED_MODEL]
    preagent heldout prepare TASK LOCAL_CLONE NEW_DIRECTORY
    preagent heldout grade TASK CANDIDATE_DIRECTORY
    preagent --help
    preagent --version

COMMANDS
    (no command)  Open the interactive task workspace when tui is enabled.
    route    Classify a prompt locally without calling an AI service.
    run      Start the selected coding agent with the ORIGINAL prompt.
    resume   Open a native session picker or resume a saved session.
    auto     Select a configured model/effort; OpenCode native variants on new sessions.
    delegates  Generate three Codex or Claude subagent definitions from the explicit auto policy.
    mcp      Serve local read-only routing and prompt review over stdio.
    eval     Score the built-in, labeled routing smoke corpus (no AI calls).
    doctor   Report installed agents and loopback Ollama availability.
    models   List models registered with local Ollama (no downloads).
    quickstart  Safe, dependency-free getting-started instructions.
    tui      Interactive terminal workspace (enabled by default).
    help     Show help for a command (e.g. preagent help run).
    heldout  Frozen task evaluation without paid coding-agent runs.

OPTIONS
    --help, -h         Show global or command-specific help.
    --json             Machine-readable route, auto preview or evaluation output.
    --verbose          Detailed local diagnostic guidance (doctor only).
    --stdin            Read an exact UTF-8 prompt from stdin (max 1 MiB).
    --prompt-file PATH Read an exact UTF-8 prompt from a file (max 1 MiB).
    --slm MODEL        Use installed Ollama model via loopback (route only).
    --slm-timeout      Total inference timeout in seconds, 1-300 (default 60).
    --slm-always       Consult SLM even on unambiguous prompts.
    --no-git           Do not inspect local Git metadata.
    --dry-run          Preview native agent arguments without launching it.
    --preset FILE      Explicit agent/model/effort profile (run or tui).
    --review           Include optional deterministic prompt guidance (route).
    --agent NAME       Choose codex (default), claude or opencode.
    --oss              Request Codex's local open-model provider mode.
    --local-provider   Explicit provider: ollama or lmstudio (requires --oss).
    --model            User-selected agent model (never guessed).
    --effort           User-selected Codex or Claude effort (not auto-applied).
    --                 End options; useful for prompts starting with hyphens.

Routing is advisory, not calibrated. Optional SLM inference needs a locally
running Ollama and an installed model; no model is downloaded automatically.
Use auto with an explicit policy for automatic model/effort selection. Prompt rewriting remains out of scope.
A Codex cloud model may incur provider charges. Use --oss with a verified
local model and runtime for a fully local execution workflow.";

pub const QUICKSTART: &str = r#"PREAGENT QUICKSTART

1. Check which coding agents are installed (nothing is launched):
       preagent doctor
       preagent doctor --verbose

2. Classify a task locally (no AI provider is contacted):
       preagent route "Fix the failing login test"

3. Preview the exact agent arguments without launching an agent:
       preagent run --dry-run "Fix the failing login test"

4. Run one installed, configured agent. Codex is the default.
   Choose the matching command below. Your agent may use paid services.
       preagent run "Fix the failing login test"
       preagent run --agent claude "Fix the failing login test"
       preagent run --agent opencode "Fix the failing login test"

For a multiline prompt AND an interactive agent terminal:
       preagent run --prompt-file task.txt

For local Codex inference, first verify an installed, compatible model:
       preagent models
       preagent run --oss --local-provider ollama --model MODEL --prompt-file task.txt

Model/provider support and charges are controlled by the selected agent.
Preagent never installs a model, selects a paid provider, or rewrites the prompt.
Run 'preagent help run' for flags or read docs/getting-started.md."#;

pub const RUN_HELP: &str = r#"USAGE
    preagent run [--agent codex|claude|opencode] [--dry-run] [--no-git]
                 [--preset FILE]
                 [--oss] [--local-provider ollama|lmstudio] [--model NAME]
                 [--effort LEVEL] [--stdin|--prompt-file PATH] [<prompt>]

EXAMPLES
    preagent run --dry-run "Fix the failing login test"
    preagent run --agent claude "Refactor this function"
    preagent run --prompt-file task.txt
    preagent run --oss --local-provider ollama --model MODEL --effort none --prompt-file task.txt

NOTES
    The original prompt is passed as one argument without a shell.
    --prompt-file preserves terminal stdin for the interactive agent.
    --stdin reads until EOF; prefer --prompt-file for interactive sessions.
    --effort is explicit only; none is Codex-only. No automatic model choice.
    --preset FILE uses an explicit profile; cannot mix with agent settings.
    Cloud agents may use paid services; verify the provider yourself. Use auto only with a verified policy.
    Use -- before a positional prompt beginning with a hyphen.
    Run 'preagent quickstart' for first-time setup."#;

pub const ROUTE_HELP: &str = r#"USAGE
    preagent route [--json] [--review] [--no-git] [--slm MODEL] [--slm-timeout SECONDS]
                   [--slm-always]
                   [--stdin|--prompt-file PATH] [<prompt>]

EXAMPLES
    preagent route "Fix the failing login test"
    preagent route --json --no-git "Update README"
    preagent route --prompt-file task.txt
    preagent route --slm INSTALLED_MODEL --slm-always "Investigate bug"
    preagent route --slm INSTALLED_MODEL --slm-timeout 15 "Investigate bug"

NOTES
    Classification is advisory and never changes a selected agent's model.
    --slm requires an installed model and loopback Ollama; it is opt-in.
    --slm-timeout sets one total connection/write/read deadline (default 60s, range 1-300s).
    It requires --slm and does not change the separate 5s model-discovery timeout.
    --stdin reads exact UTF-8 until EOF; prompt files also preserve whitespace.
    Run 'preagent quickstart' for first-time setup."#;

pub const DOCTOR_HELP: &str = r#"USAGE
    preagent doctor [--json|--verbose]

EXAMPLES
    preagent doctor
    preagent doctor --verbose
    preagent doctor --json

NOTES
    Only checks PATH and whether local Ollama accepts a loopback connection.
    Does not launch agents, authenticate, download models, or contact cloud APIs.
    On Windows, coding-agent .cmd/.bat shims are not eligible; a native .exe is required.
    --json preserves the stable machine-readable diagnostic fields."#;

pub const MODELS_HELP: &str = r#"USAGE
    preagent models [--json]

    Lists model names from an already running local Ollama instance.
    It never downloads, loads or tests a model. Model support is unverified.
    See 'preagent doctor' if localhost Ollama is unavailable."#;

pub const EVAL_HELP: &str = r#"USAGE
    preagent eval [--json]

    Run the hand-labeled routing regression smoke corpus.
    This is not a coding-agent performance benchmark."#;

pub const HELDOUT_HELP: &str = r#"USAGE
    preagent heldout list [--json]
    preagent heldout route [--json] [--slm INSTALLED_MODEL]
    preagent heldout prepare TASK LOCAL_CLONE NEW_DIRECTORY
    preagent heldout grade TASK CANDIDATE_DIRECTORY

    Experimental pinned evaluation controls. See evals/heldout/README.md.
    The unfinished v2 candidate set is not a performance benchmark."#;

pub const TUI_HELP: &str = r#"USAGE
    preagent tui [--no-git] [--preset FILE]

    Compose a task, inspect its routing, and preview the agent handoff.
    Enter analyzes, F4 opens the task in VISUAL/EDITOR (or the system
    terminal editor), Tab selects the agent, and F2 selects explicit effort.
    F3 inserts a newline. F5 opens launch review; F6 confirms from that
    screen, or Esc returns to the task. Editor commands run directly, not
    through a shell.
    Requires an interactive terminal and the tui feature (enabled by default)."#;

pub fn help(topic: Option<&str>) -> &'static str {
    match topic {
        Some("run") => RUN_HELP,
        Some("route") => ROUTE_HELP,
        Some("doctor") => DOCTOR_HELP,
        Some("models") => MODELS_HELP,
        Some("eval") => EVAL_HELP,
        Some("heldout") => HELDOUT_HELP,
        Some("quickstart") => QUICKSTART,
        Some("tui") => TUI_HELP,
        Some("delegates") => "USAGE\n    preagent delegates --policy FILE [--output NEW_DIRECTORY]\n\nPreview or export three Codex or Claude subagent definitions. Never changes an installed agent configuration or overwrites an existing directory.",
        Some("auto") => "USAGE\n    preagent auto --policy FILE [--session ID] [--dry-run] [--json] [--no-git] [--stdin|--prompt-file PATH] [<prompt>]\n\nOpt into automatic model/effort selection from all three explicitly configured risk tiers. OpenCode accepts explicit same-provider model IDs with optional #variant instead of effort keys, only for a new native chat. Use --session for an existing idle native Codex or Claude chat; no transcripts read. Dry-run previews the native command; add --json for a selection-only JSON report without prompt or session ID (requires --dry-run).",
        Some("mcp") => "USAGE\n    preagent mcp\n\nRead-only stdio MCP server for use inside existing coding agents. No agent calls or files are accessed.",
        Some("resume") => "USAGE\n    preagent resume [--agent codex|claude] [--last|--session ID] [--dry-run]\n\nOpen the native session picker by default, or select the current project's latest session or a specific session. Preagent never reads transcripts or changes the provider. Native agents may use paid services.",
        _ => HELP,
    }
}

pub fn parse(args: impl IntoIterator<Item = String>) -> Result<Action, String> {
    let mut args = args.into_iter();
    let Some(command) = args.next() else {
        return Ok(Action::Help(None));
    };
    match command.as_str() {
        "-h" | "--help" => return Ok(Action::Help(None)),
        "-V" | "--version" | "version" => return Ok(Action::Version),
        "help" => {
            let topic = args.next();
            if args.next().is_some() {
                return Err("usage: preagent help [command]".to_string());
            }
            if let Some(name) = topic.as_deref() {
                if !matches!(
                    name,
                    "run"
                        | "route"
                        | "doctor"
                        | "models"
                        | "eval"
                        | "heldout"
                        | "quickstart"
                        | "tui"
                        | "resume"
                        | "mcp"
                        | "auto"
                        | "delegates"
                ) {
                    return Err(format!("unknown help topic '{name}'"));
                }
            }
            return Ok(Action::Help(topic));
        }
        "delegates" => {
            let mut policy = None;
            let mut output = None;
            while let Some(arg) = args.next() {
                match arg.as_str() {
                    "--help" | "-h" => return Ok(Action::Help(Some(command))),
                    "--policy" if policy.is_none() => {
                        policy = Some(next_value(&mut args, "--policy")?)
                    }
                    "--output" if output.is_none() => {
                        output = Some(next_value(&mut args, "--output")?)
                    }
                    _ => {
                        return Err(
                            "usage: preagent delegates --policy FILE [--output NEW_DIRECTORY]"
                                .into(),
                        )
                    }
                }
            }
            return Ok(Action::Delegates {
                policy: policy.ok_or("delegates requires --policy FILE")?,
                output,
            });
        }
        "mcp" => {
            return match (args.next().as_deref(), args.next()) {
                (None, None) => Ok(Action::Mcp),
                (Some("--help" | "-h"), None) => Ok(Action::Help(Some(command))),
                _ => Err("usage: preagent mcp".into()),
            };
        }
        "quickstart" => {
            let next = args.next();
            return match next.as_deref() {
                None => Ok(Action::Quickstart),
                Some("--help") | Some("-h") if args.next().is_none() => {
                    Ok(Action::Help(Some(command)))
                }
                _ => Err("quickstart takes no arguments; run 'preagent quickstart'".to_string()),
            };
        }
        "tui" => {
            let mut options = Options::default();
            let mut preset = None;
            while let Some(arg) = args.next() {
                match arg.as_str() {
                    "--help" | "-h" => return Ok(Action::Help(Some(command))),
                    "--no-git" => options.no_git = true,
                    "--preset" if preset.is_none() => {
                        preset = Some(next_value(&mut args, "--preset")?)
                    }
                    _ => return Err("usage: preagent tui [--no-git] [--preset FILE]".to_owned()),
                }
            }
            if let Some(path) = preset {
                crate::preset::apply(&mut options, &path)?;
            }
            return Ok(Action::Tui(options));
        }
        "resume" => {
            let mut agent = Agent::Codex;
            let mut mode = SessionMode::Picker;
            let mut dry_run = false;
            while let Some(arg) = args.next() {
                match arg.as_str() {
                    "--help" | "-h" => return Ok(Action::Help(Some(command))),
                    "--agent" => agent = match next_value(&mut args, "--agent")?.as_str() {
                        "codex" => Agent::Codex,
                        "claude" => Agent::Claude,
                        _ => return Err("resume supports codex and claude".into()),
                    },
                    "--last" if mode == SessionMode::Picker => mode = SessionMode::Last,
                    "--session" if mode == SessionMode::Picker => {
                        let id = session_id(&mut args)?;
                        mode = SessionMode::Id(id);
                    }
                    "--dry-run" => dry_run = true,
                    _ => return Err("usage: preagent resume [--agent codex|claude] [--last|--session ID] [--dry-run]".into()),
                }
            }
            return Ok(Action::Resume {
                agent,
                mode,
                dry_run,
            });
        }
        "route" | "run" | "auto" | "eval" | "doctor" | "models" | "heldout" => {}
        _ => {
            return Err(format!(
                "unknown command '{command}'; run 'preagent --help' to list commands"
            ));
        }
    }

    let arguments: Vec<String> = args.collect();
    if command == "heldout" {
        let help = match arguments.as_slice() {
            [flag] => flag == "--help" || flag == "-h",
            [subcommand, flag] => {
                matches!(subcommand.as_str(), "list" | "route" | "prepare" | "grade")
                    && (flag == "--help" || flag == "-h")
            }
            _ => false,
        };
        if help {
            return Ok(Action::Help(Some(command)));
        }
        return crate::heldout::parse(arguments.into_iter()).map(Action::Heldout);
    }
    let mut args = arguments.into_iter();

    if command == "eval" || command == "doctor" || command == "models" {
        let mut json = false;
        let mut verbose = false;
        for option in args {
            if option == "--help" || option == "-h" {
                return Ok(Action::Help(Some(command)));
            } else if option == "--json" {
                json = true;
            } else if command == "doctor" && option == "--verbose" {
                verbose = true;
            } else {
                return Err(format!("unknown option '{option}' for {command}"));
            }
        }
        if json && verbose {
            return Err("--json and --verbose cannot be combined".to_string());
        }
        return match command.as_str() {
            "doctor" => Ok(Action::Doctor { json, verbose }),
            "models" => Ok(Action::Models { json }),
            _ => Ok(Action::Eval { json }),
        };
    }

    let is_auto = command == "auto";
    let is_run = command == "run" || is_auto;
    let mut options = Options::default();
    let mut prompt_words = Vec::new();
    let mut preset = None;
    let mut explicit_agent_settings = false;
    let mut policy = None;
    let mut auto_session = None;
    while let Some(argument) = args.next() {
        match argument.as_str() {
            "--help" | "-h" => return Ok(Action::Help(Some(command))),
            "--" => {
                prompt_words.extend(args);
                break;
            }
            "--no-git" => options.no_git = true,
            "--stdin" => options.stdin = true,
            "--prompt-file" if options.prompt_file.is_none() => {
                options.prompt_file = Some(next_value(&mut args, "--prompt-file")?);
            }
            "--slm" if !is_run => options.slm = Some(next_value(&mut args, "--slm")?),
            "--slm-timeout" if !is_run => {
                let raw = args
                    .next()
                    .ok_or_else(|| "missing value for --slm-timeout".to_string())?;
                let timeout = raw.parse::<u64>().ok().filter(|seconds| {
                    (1..=crate::slm::MAX_INFERENCE_TIMEOUT_SECS).contains(seconds)
                });
                options.slm_timeout_secs = Some(timeout.ok_or_else(|| {
                    format!(
                        "--slm-timeout must be an integer from 1 to {} seconds",
                        crate::slm::MAX_INFERENCE_TIMEOUT_SECS
                    )
                })?);
            }
            "--slm-always" if !is_run => options.slm_always = true,
            "--json" if !is_run || is_auto => options.json = true,
            "--review" if !is_run => options.review = true,
            "--preset" if is_run && preset.is_none() => {
                preset = Some(next_value(&mut args, "--preset")?)
            }
            "--dry-run" if is_run => options.dry_run = true,
            "--policy" if is_auto && policy.is_none() => {
                policy = Some(next_value(&mut args, "--policy")?)
            }
            "--session" if is_auto && auto_session.is_none() => {
                let id = session_id(&mut args)?;
                auto_session = Some(id);
            }
            "--agent" if is_run => {
                explicit_agent_settings = true;
                options.agent = match next_value(&mut args, "--agent")?.as_str() {
                    "codex" => Agent::Codex,
                    "claude" => Agent::Claude,
                    "opencode" => Agent::OpenCode,
                    _ => return Err("--agent must be codex, claude or opencode".to_string()),
                };
            }
            "--oss" if is_run => {
                explicit_agent_settings = true;
                options.oss = true;
            }
            "--model" if is_run => {
                explicit_agent_settings = true;
                let model = next_value(&mut args, "--model")?;
                if model.chars().any(char::is_control) {
                    return Err("--model must not contain control characters".into());
                }
                if model.trim().is_empty() {
                    return Err("--model must not be blank".into());
                }
                options.model = Some(model);
            }
            "--effort" if is_run => {
                explicit_agent_settings = true;
                options.effort = Some(next_value(&mut args, "--effort")?);
            }
            "--local-provider" if is_run => {
                explicit_agent_settings = true;
                options.local_provider = Some(next_value(&mut args, "--local-provider")?);
            }
            _ if argument.starts_with('-') => {
                return Err(format!("unknown option '{argument}' for {command}"));
            }
            _ => prompt_words.push(argument),
        }
    }

    if options.stdin && options.prompt_file.is_some() {
        return Err("--stdin and --prompt-file are mutually exclusive".into());
    }
    if (options.stdin || options.prompt_file.is_some()) && !prompt_words.is_empty() {
        return Err("prompt sources cannot be combined with a positional prompt".into());
    }
    options.prompt = prompt_words.join(" ");
    if !options.stdin && options.prompt_file.is_none() && options.prompt.trim().is_empty() {
        return Err("a non-empty prompt is required".to_string());
    }
    if is_auto {
        if options.json && !options.dry_run {
            return Err("auto --json requires --dry-run; no agent was started".into());
        }
        if explicit_agent_settings || preset.is_some() {
            return Err("auto uses only --policy for agent/model/effort settings".into());
        }
        return Ok(Action::Auto {
            options,
            policy: policy.ok_or("auto requires --policy FILE")?,
            session: auto_session,
        });
    }
    if is_run {
        if let Some(path) = preset {
            if explicit_agent_settings {
                return Err(
                    "--preset cannot be mixed with explicit agent, model, effort or provider flags"
                        .into(),
                );
            }
            crate::preset::apply(&mut options, &path)?;
        }
        if options.agent != Agent::Codex && (options.oss || options.local_provider.is_some()) {
            return Err("--oss and --local-provider are Codex-only options".to_string());
        }
        if options.agent == Agent::OpenCode && options.effort.is_some() {
            return Err(
                "--effort is not portable to OpenCode; set a native model variant".to_string(),
            );
        }
        if let Some(provider) = &options.local_provider {
            if provider != "ollama" && provider != "lmstudio" {
                return Err("local provider must be 'ollama' or 'lmstudio'".to_string());
            }
            if !options.oss {
                return Err("--local-provider requires --oss".to_string());
            }
        }
        if let Some(effort) = &options.effort {
            let levels: &[&str] = if options.agent == Agent::Claude {
                &["low", "medium", "high", "xhigh", "max", "ultracode"]
            } else {
                &[
                    "none", "minimal", "low", "medium", "high", "xhigh", "max", "ultra",
                ]
            };
            if !levels.contains(&effort.as_str()) {
                return Err(format!(
                    "unsupported {} effort; choose {}",
                    options.agent.as_str(),
                    levels.join(", ")
                ));
            }
        }
        Ok(Action::Run(options))
    } else {
        if options.slm_always && options.slm.is_none() {
            return Err("--slm-always requires --slm MODEL".to_string());
        }
        if options.slm_timeout_secs.is_some() && options.slm.is_none() {
            return Err("--slm-timeout requires --slm MODEL".to_string());
        }
        Ok(Action::Route(options))
    }
}

fn session_id(args: &mut impl Iterator<Item = String>) -> Result<String, String> {
    let id = next_value(args, "--session")?;
    if id.trim().is_empty() || id.len() > 1024 || id.chars().any(char::is_control) {
        return Err("invalid session identifier".into());
    }
    Ok(id)
}

fn next_value(args: &mut impl Iterator<Item = String>, option: &str) -> Result<String, String> {
    match args.next() {
        Some(value) if !value.is_empty() && !value.starts_with('-') => Ok(value),
        _ => Err(format!("missing value for {option}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse_words(words: &[&str]) -> Result<Action, String> {
        parse(words.iter().map(|s| (*s).to_string()))
    }

    #[test]
    fn eval_has_no_side_effects_or_prompt() {
        assert_eq!(
            parse_words(&["eval"]).unwrap(),
            Action::Eval { json: false }
        );
        assert_eq!(
            parse_words(&["eval", "--json"]).unwrap(),
            Action::Eval { json: true }
        );
        assert!(parse_words(&["eval", "--model", "foo"]).is_err());
    }

    #[test]
    fn local_slm_requires_explicit_route_opt_in() {
        let Action::Route(options) =
            parse_words(&["route", "--slm", "qwen3.5:2b", "--slm-always", "fix"]).unwrap()
        else {
            panic!("expected route");
        };
        assert_eq!(options.slm.as_deref(), Some("qwen3.5:2b"));
        assert!(options.slm_always);
        assert!(parse_words(&["route", "--slm-always", "fix"]).is_err());
        assert!(parse_words(&["run", "--slm", "model", "fix"]).is_err());
    }

    #[test]
    fn slm_timeout_is_bounded_explicit_and_route_only() {
        let Action::Route(defaults) = parse_words(&["route", "--slm", "model", "fix"]).unwrap()
        else {
            panic!("expected route");
        };
        assert_eq!(defaults.slm_timeout_secs, None);
        assert_eq!(crate::slm::DEFAULT_INFERENCE_TIMEOUT_SECS, 60);

        for seconds in ["1", "15", "300"] {
            let Action::Route(options) =
                parse_words(&["route", "--slm", "model", "--slm-timeout", seconds, "fix"]).unwrap()
            else {
                panic!("expected route");
            };
            assert_eq!(options.slm_timeout_secs, Some(seconds.parse().unwrap()));
        }
        for seconds in ["0", "-1", "301", "nope", "18446744073709551616"] {
            assert!(
                parse_words(&["route", "--slm", "model", "--slm-timeout", seconds, "fix",])
                    .is_err()
            );
        }
        assert!(parse_words(&["route", "--slm-timeout", "15", "fix"])
            .unwrap_err()
            .contains("requires --slm MODEL"));
        assert!(parse_words(&["route", "--slm", "model", "--slm-timeout"])
            .unwrap_err()
            .contains("missing value"));
        assert!(parse_words(&["run", "--slm-timeout", "15", "fix"]).is_err());

        let Action::Route(literal) = parse_words(&["route", "--", "--slm-timeout", "15"]).unwrap()
        else {
            panic!("expected route");
        };
        assert_eq!(literal.prompt, "--slm-timeout 15");
        assert_eq!(literal.slm_timeout_secs, None);
    }

    #[test]
    fn agent_specific_options_are_validated() {
        assert!(parse_words(&["run", "--agent", "claude", "--oss", "fix"]).is_err());
        assert!(parse_words(&["run", "--agent", "opencode", "--effort", "high", "fix"]).is_err());
        assert!(parse_words(&["run", "--agent", "claude", "--effort", "minimal", "fix"]).is_err());
        assert!(parse_words(&["run", "--agent", "claude", "--effort", "xhigh", "fix"]).is_ok());
        assert!(parse_words(&["run", "--agent", "claude", "--effort", "ultracode", "fix"]).is_ok());
        assert!(parse_words(&["run", "--agent", "other", "fix"]).is_err());
        let Action::Run(options) = parse_words(&["run", "--agent", "opencode", "Fix bug"]).unwrap()
        else {
            panic!("expected run");
        };
        assert_eq!(options.agent, Agent::OpenCode);
    }

    #[test]
    fn models_accepts_json_without_prompt() {
        assert_eq!(
            parse_words(&["models"]).unwrap(),
            Action::Models { json: false }
        );
        assert_eq!(
            parse_words(&["models", "--json"]).unwrap(),
            Action::Models { json: true }
        );
        assert!(parse_words(&["models", "unexpected"]).is_err());
    }

    #[test]
    fn doctor_accepts_json_without_prompt() {
        assert_eq!(
            parse_words(&["doctor"]).unwrap(),
            Action::Doctor {
                json: false,
                verbose: false
            }
        );
        assert_eq!(
            parse_words(&["doctor", "--json"]).unwrap(),
            Action::Doctor {
                json: true,
                verbose: false
            }
        );
        assert!(parse_words(&["doctor", "unexpected"]).is_err());
        assert!(parse_words(&["doctor", "--bad"])
            .unwrap_err()
            .contains("for doctor"));
        assert_eq!(
            parse_words(&["doctor", "--verbose"]).unwrap(),
            Action::Doctor {
                json: false,
                verbose: true
            }
        );
        assert!(parse_words(&["doctor", "--verbose", "--json"]).is_err());
    }

    #[test]
    fn heldout_parser_is_separate_from_legacy_smoke_evaluation() {
        assert!(matches!(
            parse_words(&["heldout", "list"]).unwrap(),
            Action::Heldout(crate::heldout::Command::List { json: false })
        ));
        assert!(parse_words(&["heldout", "route", "--slm"]).is_err());
        assert!(parse_words(&["heldout", "grade", "task"]).is_err());
    }

    #[test]
    fn stdin_is_explicit_and_exclusive_with_positional_prompt() {
        let Action::Run(options) = parse_words(&["run", "--stdin", "--no-git"]).unwrap() else {
            panic!("expected run");
        };
        assert!(options.stdin);
        assert!(options.prompt.is_empty());
        let Action::Route(options) = parse_words(&["route", "--stdin", "--json"]).unwrap() else {
            panic!("expected route");
        };
        assert!(options.stdin);
        assert!(parse_words(&["run", "--stdin", "extra"]).is_err());
        assert!(parse_words(&["route", "extra", "--stdin"]).is_err());
        assert!(parse_words(&["route", "--stdin", "--", "extra"]).is_err());
        assert!(parse_words(&["run", "--stdin", "--", "--model"]).is_err());
        let Action::Run(file) =
            parse_words(&["run", "--prompt-file", "task.txt", "--agent", "claude"]).unwrap()
        else {
            panic!("expected file prompt");
        };
        assert_eq!(file.prompt_file.as_deref(), Some("task.txt"));
        assert!(parse_words(&["run", "--prompt-file", "a.txt", "--stdin"]).is_err());
        assert!(parse_words(&["route", "--prompt-file", "a.txt", "fix"]).is_err());
        assert!(
            parse_words(&["route", "--prompt-file", "a.txt", "--prompt-file", "b.txt"]).is_err()
        );
        assert!(parse_words(&["run", "--prompt-file"]).is_err());
    }

    #[test]
    fn defaults_to_help() {
        assert_eq!(parse_words(&[]).unwrap(), Action::Help(None));
        assert_eq!(parse_words(&["--help"]).unwrap(), Action::Help(None));
        assert_eq!(
            parse_words(&["help", "run"]).unwrap(),
            Action::Help(Some("run".to_string()))
        );
        assert_eq!(
            parse_words(&["route", "--help"]).unwrap(),
            Action::Help(Some("route".to_string()))
        );
        assert_eq!(
            parse_words(&["heldout", "list", "--help"]).unwrap(),
            Action::Help(Some("heldout".to_string()))
        );
        assert_eq!(parse_words(&["quickstart"]).unwrap(), Action::Quickstart);
        assert!(parse_words(&["help", "unknown"]).is_err());
        assert!(parse_words(&["help", "run", "extra"]).is_err());
        assert!(parse_words(&["quickstart", "extra"]).is_err());
        let Action::Run(options) = parse_words(&["run", "--", "--help"]).unwrap() else {
            panic!("expected literal positional prompt");
        };
        assert_eq!(options.prompt, "--help");
    }

    #[test]
    fn route_accepts_json_and_multiple_words() {
        let Action::Route(options) =
            parse_words(&["route", "--json", "fix", "the", "bug"]).unwrap()
        else {
            panic!("expected route");
        };
        assert!(options.json);
        assert_eq!(options.prompt, "fix the bug");
    }

    #[test]
    fn preserves_leading_hyphen_with_separator() {
        let Action::Route(options) = parse_words(&["route", "--", "--fix it"]).unwrap() else {
            panic!("expected route");
        };
        assert_eq!(options.prompt, "--fix it");
    }

    #[test]
    fn rejects_invalid_provider() {
        assert!(parse_words(&["run", "--oss", "--local-provider", "other", "fix"]).is_err());
        assert!(parse_words(&["run", "--local-provider", "ollama", "fix"]).is_err());
    }

    #[test]
    fn rejects_unknown_flags_and_missing_values() {
        assert!(parse_words(&["route", "--model", "abc"]).is_err());
        assert!(parse_words(&["run", "--model"]).is_err());
        assert!(parse_words(&["route", "   "]).is_err());
        assert!(parse_words(&["run", "--model", "-h", "fix"]).is_err());
        assert!(parse_words(&["run", "--model", "--help", "fix"]).is_err());
        assert!(parse_words(&["run", "--prompt-file", "--help"]).is_err());
        assert!(parse_words(&["run", "--model", "-c", "fix"]).is_err());
    }

    #[test]
    fn allows_explicit_user_model_and_effort() {
        let Action::Run(options) = parse_words(&[
            "run",
            "--model",
            "installed-model",
            "--effort",
            "low",
            "fix",
        ])
        .unwrap() else {
            panic!("expected run");
        };
        assert_eq!(options.model.as_deref(), Some("installed-model"));
        assert_eq!(options.effort.as_deref(), Some("low"));
    }
}
