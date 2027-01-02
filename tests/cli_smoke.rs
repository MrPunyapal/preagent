use std::io::{ErrorKind, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::process::Command;
use std::process::Stdio;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

static SCRATCH_ID: AtomicU64 = AtomicU64::new(0);

struct Scratch(std::path::PathBuf);

impl Scratch {
    fn new() -> Self {
        let path = std::env::temp_dir().join(format!(
            "preagent-test-{}-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos(),
            SCRATCH_ID.fetch_add(1, Ordering::Relaxed)
        ));
        std::fs::create_dir(&path).unwrap();
        Self(path)
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn preagent(arguments: &[&str]) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_preagent"))
        .args(arguments)
        .output()
        .expect("preagent binary should run")
}

#[test]
fn config_files_allow_one_leading_utf8_bom() {
    let scratch = Scratch::new();
    let path = scratch.0.join("config.preagent");
    let policy = "agent=codex\nsimple_model=small\nsimple_effort=low\nstandard_model=middle\nstandard_effort=medium\ncomplex_model=large\ncomplex_effort=high\n";
    for (command, flag, config) in [
        ("run", "--preset", "agent=codex\nmodel=small\neffort=low\n"),
        ("auto", "--policy", policy),
    ] {
        let preview = |bytes: &[u8]| {
            std::fs::write(&path, bytes).unwrap();
            preagent(&[
                command,
                flag,
                path.to_str().unwrap(),
                "--no-git",
                "--dry-run",
                "Fix README typo",
            ])
        };
        let plain = preview(config.as_bytes());
        assert!(plain.status.success(), "{command}");
        let marked = format!("\u{feff}{config}");
        let output = preview(marked.as_bytes());
        assert!(output.status.success(), "{command}");
        assert_eq!(output.stdout, plain.stdout);
        assert_eq!(output.stderr, plain.stderr);

        let duplicate = format!("\u{feff}{marked}");
        let later_key = config.replacen('\n', "\n\u{feff}", 1);
        let mut oversized = marked.into_bytes();
        oversized.resize(8192, b' ');
        assert!(preview(&oversized).status.success());
        oversized.push(b' ');
        for invalid in [
            duplicate.as_bytes(),
            later_key.as_bytes(),
            b"\xef\xbb\xbf\xff",
            &oversized,
        ] {
            let output = preview(invalid);
            assert!(!output.status.success(), "{command}");
            assert!(output.stdout.is_empty());
        }
    }
}

#[test]
fn mixed_documentation_and_debugging_auto_preview_preserves_prompt() {
    let scratch = Scratch::new();
    let policy = scratch.0.join("routing.preagent");
    std::fs::write(
        &policy,
        "agent=codex\nsimple_model=small\nsimple_effort=low\nstandard_model=middle\nstandard_effort=medium\ncomplex_model=large\ncomplex_effort=high\n",
    )
    .unwrap();
    let standard = [
        ("tier", "standard"),
        ("model", "middle"),
        ("effort", "medium"),
    ];
    let simple = [("tier", "simple"), ("model", "small"), ("effort", "low")];
    for (task, expected) in [
        ("Fix a README typo and fix the failing login test", standard),
        ("Fix the failing login test and fix a README typo", standard),
        ("Fix a README typo and repair failing login tests", standard),
        ("Repair failing login tests and fix a README typo", standard),
        ("Fix the README typo", simple),
        ("Fix README typo", standard),
        ("Fix a README typo", simple),
        ("Fix a typo in the README test example", simple),
    ] {
        let output = preagent(&[
            "auto",
            "--dry-run",
            "--json",
            "--no-git",
            "--policy",
            policy.to_str().unwrap(),
            task,
        ]);
        assert!(output.status.success(), "{task}");
        assert!(output.stderr.is_empty());
        let json = String::from_utf8(output.stdout).unwrap();
        let uncertain = task == "Fix README typo";
        assert!(
            json.contains(&format!("\"uncertain\":{uncertain}")),
            "{task}: {json}"
        );
        for (key, value) in expected {
            assert!(
                json.contains(&format!("\"{key}\":\"{value}\"")),
                "{task}: {json}"
            );
        }
        assert!(json.contains("\"launched\":false"));
    }

    let prompt = "Fix a README typo and repair the worker crash";
    let output = preagent(&[
        "auto",
        "--dry-run",
        "--no-git",
        "--policy",
        policy.to_str().unwrap(),
        prompt,
    ]);
    assert!(output.status.success());
    let preview = String::from_utf8(output.stdout).unwrap();
    assert!(
        preview.contains("standard tier -> codex model middle / effort medium"),
        "{preview}"
    );
    assert!(preview
        .lines()
        .any(|line| line.starts_with("Agent arguments: ")
            && line.ends_with(&format!(" \"--\" {prompt:?}"))));
    assert!(preview.contains("No agent was started."));
}

#[test]
fn tui_help_and_noninteractive_errors_are_actionable() {
    let help = preagent(&["tui", "--help"]);
    assert!(help.status.success());
    assert!(String::from_utf8_lossy(&help.stdout).contains("F6 confirms"));
    let invalid = preagent(&["tui", "--agent", "codex"]);
    assert_eq!(invalid.status.code(), Some(2));
    let output = preagent(&["tui", "--no-git"]);
    assert_eq!(output.status.code(), Some(1));
    assert!(output.stdout.is_empty());
    let message = String::from_utf8(output.stderr).unwrap();
    #[cfg(feature = "tui")]
    assert!(message.contains("interactive terminal is required"));
    #[cfg(not(feature = "tui"))]
    assert!(message.contains("rebuild without '--no-default-features'"));
}

#[cfg(feature = "mcp")]
#[test]
fn offline_route_json_contract() {
    let output = preagent(&["route", "--no-git", "--json", "Fix README typo"]);
    assert!(output.status.success());
    assert!(output.stderr.is_empty());
    let report: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(report["intent"], "documentation");
    assert_eq!(report["tier"], "simple");
    assert_eq!(report["recommended_tier"], "simple");
    assert_eq!(report["suggested_effort"], "low");
    assert_eq!(report["uncertain"], true);
    assert_eq!(report["is_repo"], false);
    assert_eq!(report["changed_files"], 0);
    assert_eq!(report["heuristic_score"], 0);
    assert_eq!(report["slm_status"], "not_requested");
    for key in [
        "model_override",
        "slm_tier",
        "slm_error",
        "investigation_hint",
    ] {
        assert_eq!(report.get(key), Some(&serde_json::Value::Null));
    }
    let reasons = report["reasons"].as_array().unwrap();
    assert!(!reasons.is_empty());
    assert!(reasons.iter().all(serde_json::Value::is_string));

    let invalid = preagent(&[
        "route",
        "--no-git",
        "--json",
        "--unknown",
        "Fix README typo",
    ]);
    assert_eq!(invalid.status.code(), Some(2));
    assert!(invalid.stdout.is_empty());
    assert!(String::from_utf8(invalid.stderr)
        .unwrap()
        .contains("unknown option"));
}

fn assert_preview_json(actual: &str, expected: &str) {
    #[cfg(feature = "mcp")]
    {
        let report: serde_json::Value = serde_json::from_str(actual).unwrap();
        let expected: serde_json::Value = serde_json::from_str(expected).unwrap();
        for (key, value) in expected.as_object().unwrap() {
            assert_eq!(report.get(key), Some(value), "{key}");
        }
        for key in ["prompt", "session", "session_id", "arguments"] {
            assert!(report.get(key).is_none(), "{key}");
        }
    }
    #[cfg(not(feature = "mcp"))]
    assert_eq!(actual.trim(), expected);
    assert!(!actual.contains("SYNTHETIC_PRIVATE"));
}

#[test]
fn route_json_is_machine_readable_and_uses_no_model_override() {
    let output = preagent(&["route", "--no-git", "--json", "Fix authentication bug"]);
    assert!(output.status.success());
    let stdout = String::from_utf8(output.stdout).unwrap();
    assert!(stdout.starts_with('{'));
    assert!(stdout.contains("\"tier\":\"complex\""));
    assert!(stdout.contains("\"model_override\":null"));
    assert!(stdout.contains("\"investigation_hint\":null"));
}

#[test]
fn uncertain_routes_show_review_before_provisional_effort() {
    let prompt = "The nightly job occasionally runs twice. Find out why and make it safe to retry.";
    let output = preagent(&["route", "--no-git", prompt]);
    assert!(output.status.success());
    let text = String::from_utf8(output.stdout).unwrap();
    assert!(text.starts_with("Review recommended:"));
    assert!(text
        .lines()
        .nth(1)
        .unwrap()
        .contains("repeat any side effects"));
    assert!(text.contains("Tier: standard (provisional)"));
    assert!(text.contains("Suggested effort: medium (provisional, not applied)"));
    assert!(text.contains("Recommended tier: standard (provisional, not applied)"));

    let output = preagent(&["route", "--no-git", "--json", prompt]);
    assert!(output.status.success());
    let json = String::from_utf8(output.stdout).unwrap();
    assert!(json.contains("\"uncertain\":true"));
    assert!(json.contains("\"recommended_tier\":\"standard\""));
    assert!(json.contains("\"suggested_effort\":\"medium\""));
    assert!(json.contains("\"slm_status\":\"not_requested\""));
    assert!(json.contains("\"investigation_hint\":\"note when the duplicate runs occur"));
    assert!(!json.contains("Before choosing effort"));

    let output = preagent(&["run", "--no-git", "--dry-run", prompt]);
    assert!(output.status.success());
    let text = String::from_utf8(output.stdout).unwrap();
    assert!(text.starts_with("Review recommended:"));
    assert!(text.contains("what triggers them"));
    assert!(text.contains(&format!("Agent arguments: codex \"--\" {prompt:?}")));
    assert!(text.contains("No agent was started"));

    let output = preagent(&["route", "--no-git", "Add pagination to the users API"]);
    assert!(output.status.success());
    let text = String::from_utf8(output.stdout).unwrap();
    assert!(!text.contains("Review recommended:"));
    assert!(!text.contains("Before choosing effort:"));
    assert!(text.contains("Recommended tier: standard (not applied)"));
}

#[test]
fn investigation_guidance_distinguishes_symptoms_from_known_risk() {
    for (prompt, expected, tier) in [
        (
            "Our exports sometimes stop halfway. Track down the cause.",
            "capture the last completed step",
            "standard",
        ),
        (
            "The displayed total is wrong. Find out why.",
            "capture a failing example",
            "simple",
        ),
    ] {
        let output = preagent(&["route", "--no-git", prompt]);
        assert!(output.status.success());
        let text = String::from_utf8(output.stdout).unwrap();
        assert!(text.lines().nth(1).unwrap().contains(expected));
        assert!(text.contains(&format!("Tier: {tier} (provisional)")));
    }

    for (prompt, expected) in [
        (
            "Correct a spelling mistake in the help text for database migrations.",
            "simple",
        ),
        (
            "Fix a race condition that runs the nightly job twice. Make it safe to retry.",
            "complex",
        ),
    ] {
        let output = preagent(&["route", "--no-git", prompt]);
        assert!(output.status.success());
        let text = String::from_utf8(output.stdout).unwrap();
        assert!(text.contains(&format!("Tier: {expected} (advisory)")));
        assert!(!text.contains("Before choosing effort:"));
    }
}

#[test]
fn stdin_prompt_is_opt_in_preserves_exact_text_and_bounds_input() {
    let prompt = "  Fix \"登录\" 🦀\nsecond line & echo unsafe\n";
    let mut child = Command::new(env!("CARGO_BIN_EXE_preagent"))
        .args(["run", "--dry-run", "--no-git", "--stdin"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(prompt.as_bytes())
        .unwrap();
    let output = child.wait_with_output().unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let stdout = String::from_utf8(output.stdout).unwrap();
    assert!(stdout.contains(&format!("{prompt:?}")));
    assert!(stdout.contains("No agent was started"));

    let empty = Command::new(env!("CARGO_BIN_EXE_preagent"))
        .args(["route", "--no-git", "--stdin"])
        .stdin(Stdio::null())
        .output()
        .unwrap();
    assert_eq!(empty.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&empty.stderr).contains("non-empty stdin prompt"));

    let oversized = Command::new(env!("CARGO_BIN_EXE_preagent"))
        .args(["route", "--no-git", "--stdin"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    // Write one byte over the maximum; no agent will be launched.
    let mut oversized = oversized;
    oversized
        .stdin
        .take()
        .unwrap()
        .write_all(&vec![b'x'; 1024 * 1024 + 1])
        .unwrap();
    let result = oversized.wait_with_output().unwrap();
    assert_eq!(result.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&result.stderr).contains("1 MiB limit"));
}

#[test]
fn prompt_file_preserves_multiline_bytes_and_keeps_stdin_available() {
    let scratch = Scratch::new();
    let prompt = "  Fix \"登录\" 🦀\nsecond line ; not shell\n";
    let path = scratch.0.join("task.txt");
    std::fs::write(&path, prompt).unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_preagent"))
        .args(["run", "--dry-run", "--no-git", "--prompt-file", "task.txt"])
        .current_dir(&scratch.0)
        .stdin(Stdio::null())
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(String::from_utf8_lossy(&output.stdout).contains(&format!("{prompt:?}")));

    let missing = Command::new(env!("CARGO_BIN_EXE_preagent"))
        .args(["route", "--prompt-file", "missing.txt"])
        .current_dir(&scratch.0)
        .output()
        .unwrap();
    assert_eq!(missing.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&missing.stderr).contains("cannot open prompt file"));

    std::fs::write(&path, vec![b'x'; 1024 * 1024 + 1]).unwrap();
    let large = Command::new(env!("CARGO_BIN_EXE_preagent"))
        .args(["route", "--prompt-file", "task.txt"])
        .current_dir(&scratch.0)
        .output()
        .unwrap();
    assert_eq!(large.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&large.stderr).contains("1 MiB limit"));
}

#[test]
fn agent_previews_reject_nul_in_prompt_sources_without_affecting_route() {
    let scratch = Scratch::new();
    let name = "task with spaces.txt";
    let prompt = "Fix \"登录\"\0retry";
    std::fs::write(scratch.0.join(name), prompt).unwrap();
    std::fs::write(
        scratch.0.join("routing.policy"),
        "agent=codex\nsimple_model=small\nsimple_effort=low\nstandard_model=middle\nstandard_effort=medium\ncomplex_model=large\ncomplex_effort=high\n",
    )
    .unwrap();

    let invoke = |args: &[&str]| {
        let mut child = Command::new(env!("CARGO_BIN_EXE_preagent"))
            .args(args)
            .env("PATH", &scratch.0)
            .current_dir(&scratch.0)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        if args.contains(&"--stdin") {
            child
                .stdin
                .take()
                .unwrap()
                .write_all(prompt.as_bytes())
                .unwrap();
        }
        child.wait_with_output().unwrap()
    };
    for args in [
        vec!["run", "--dry-run", "--no-git", "--prompt-file", name],
        vec!["run", "--dry-run", "--no-git", "--stdin"],
        vec![
            "auto",
            "--dry-run",
            "--json",
            "--no-git",
            "--policy",
            "routing.policy",
            "--stdin",
        ],
    ] {
        let output = invoke(&args);
        assert_eq!(output.status.code(), Some(2), "{args:?}");
        assert!(output.stdout.is_empty(), "{args:?}");
        assert!(String::from_utf8_lossy(&output.stderr).contains("NUL"));
    }

    let route = invoke(&["route", "--no-git", "--prompt-file", name]);
    assert!(route.status.success());
    assert!(route.stderr.is_empty());
}

#[test]
fn invalid_utf8_prompt_sources_fail_cleanly() {
    let scratch = Scratch::new();
    let invalid = [b'f', 0xff, 0xfe];
    let path = scratch.0.join("invalid.txt");
    std::fs::write(&path, invalid).unwrap();

    let from_file = Command::new(env!("CARGO_BIN_EXE_preagent"))
        .args(["route", "--prompt-file", "invalid.txt"])
        .current_dir(&scratch.0)
        .output()
        .unwrap();
    assert_eq!(from_file.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&from_file.stderr).contains("must be valid UTF-8"));
    assert!(from_file.stdout.is_empty());

    let mut from_stdin = Command::new(env!("CARGO_BIN_EXE_preagent"))
        .args(["route", "--stdin"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    from_stdin
        .stdin
        .take()
        .unwrap()
        .write_all(&invalid)
        .unwrap();
    let from_stdin = from_stdin.wait_with_output().unwrap();
    assert_eq!(from_stdin.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&from_stdin.stderr).contains("must be valid UTF-8"));
    assert!(from_stdin.stdout.is_empty());
}

#[test]
fn opencode_dry_run_keeps_help_as_a_literal_prompt() {
    let output = preagent(&[
        "run",
        "--agent",
        "opencode",
        "--no-git",
        "--dry-run",
        "--",
        "--help",
    ]);
    assert!(output.status.success());
    let preview = String::from_utf8(output.stdout).unwrap();
    assert!(
        preview.contains("Agent arguments: opencode \"mini\" \"--prompt=--help\""),
        "{preview}"
    );
    assert!(preview.contains("No agent was started."));
}

#[test]
fn run_dry_run_does_not_need_codex_installed() {
    let output = preagent(&[
        "run",
        "--dry-run",
        "--no-git",
        "--oss",
        "--local-provider",
        "ollama",
        "Fix typo in README",
    ]);
    assert!(output.status.success());
    let stdout = String::from_utf8(output.stdout).unwrap();
    assert!(stdout.contains("No agent was started"));
    assert!(stdout.contains("--oss"));
}

#[test]
fn first_run_help_is_safe_and_command_specific() {
    for arguments in [
        vec!["quickstart"],
        vec!["help", "run"],
        vec!["run", "--help"],
        vec!["help", "route"],
        vec!["doctor", "--help"],
        vec!["heldout", "list", "--help"],
    ] {
        let output = preagent(&arguments);
        assert!(output.status.success(), "{arguments:?}");
        assert!(output.stderr.is_empty());
    }
    let quickstart = preagent(&["quickstart"]);
    let output = String::from_utf8(quickstart.stdout).unwrap();
    assert!(output.contains("preagent run --dry-run"));
    assert!(output.contains("preagent doctor"));
    assert!(output.contains("Codex is the default"));
    assert!(output.contains("preagent run --agent claude "));
    assert!(output.contains("preagent run --agent opencode "));
    assert!(output.contains("never installs a model"));

    let run_help = String::from_utf8(preagent(&["run", "--help"]).stdout).unwrap();
    assert!(run_help.contains("--prompt-file"));
    assert!(run_help.contains("terminal stdin"));

    let expected_auto = "    preagent auto --policy FILE [--session ID] [--dry-run] [--json] [--no-git] [--stdin|--prompt-file PATH] [<prompt>]";
    for args in [&["--help"][..], &["auto", "--help"][..]] {
        let output = preagent(args);
        assert!(output.status.success(), "{args:?}");
        assert!(output.stderr.is_empty());
        let text = String::from_utf8(output.stdout).unwrap();
        let usage = text
            .lines()
            .find(|line| line.starts_with("    preagent auto "));
        assert_eq!(usage, Some(expected_auto), "{args:?}");
    }

    let expected_resume = [
        "USAGE",
        "    preagent resume [--agent codex|claude] [--last|--session ID] [--dry-run]",
        "",
        "Open the native session picker by default, or select the current project's latest session or a specific session. Preagent never reads transcripts or changes the provider. Native agents may use paid services.",
    ];
    for args in [["resume", "--help"], ["help", "resume"]] {
        let output = preagent(&args);
        assert!(output.status.success(), "{args:?}");
        assert!(output.stderr.is_empty());
        let text = String::from_utf8(output.stdout).unwrap();
        assert_eq!(
            text.lines().collect::<Vec<_>>(),
            expected_resume,
            "{args:?}"
        );
    }

    let literal = preagent(&["run", "--dry-run", "--no-git", "--", "--help"]);
    assert!(literal.status.success());
    assert!(String::from_utf8(literal.stdout)
        .unwrap()
        .contains(r#""--help""#));

    let global_help = String::from_utf8(preagent(&["--help"]).stdout).unwrap();
    assert!(global_help.contains("preagent doctor [--json|--verbose]"));
}

#[test]
fn rejects_invalid_flags() {
    let output = preagent(&["route", "--bad-option", "prompt"]);
    assert_eq!(output.status.code(), Some(2));
}

#[test]
fn blank_session_ids_are_rejected_before_preview() {
    let scratch = Scratch::new();
    let policy = scratch.0.join("routing.preagent");
    std::fs::write(
        &policy,
        "agent=codex\nsimple_model=small\nsimple_effort=low\nstandard_model=middle\nstandard_effort=medium\ncomplex_model=large\ncomplex_effort=high\n",
    )
    .unwrap();
    for id in ["   ", "\u{00a0}\u{3000}"] {
        for output in [
            preagent(&["resume", "--dry-run", "--session", id]),
            preagent(&[
                "auto",
                "--dry-run",
                "--no-git",
                "--json",
                "--policy",
                policy.to_str().unwrap(),
                "--session",
                id,
                "Fix README typo",
            ]),
        ] {
            assert_eq!(output.status.code(), Some(2));
            assert!(output.stdout.is_empty());
            assert!(String::from_utf8(output.stderr)
                .unwrap()
                .contains("invalid session identifier"));
        }
    }
}

#[test]
fn explicit_model_rejects_blank_values_without_echoing_them() {
    for model in ["   ", "\u{00a0}\u{3000}"] {
        let output = preagent(&[
            "run",
            "--no-git",
            "--dry-run",
            "--model",
            model,
            "Fix README typo",
        ]);
        assert_eq!(output.status.code(), Some(2));
        assert!(output.stdout.is_empty());
        assert_eq!(
            String::from_utf8(output.stderr)
                .unwrap()
                .replace("\r\n", "\n"),
            "preagent: --model must not be blank\nRun 'preagent --help' for usage.\n"
        );
    }
}

#[test]
fn explicit_model_rejects_controls_without_echoing_the_value() {
    for model in ["small\nlarge", "small\tlarge", "small\u{1b}large"] {
        let output = preagent(&["run", "--dry-run", "--no-git", "--model", model, "Fix typo"]);
        assert_eq!(output.status.code(), Some(2));
        assert!(output.stdout.is_empty());
        assert_eq!(
            String::from_utf8(output.stderr).unwrap().replace("\r\n", "\n").trim_end(),
            "preagent: --model must not contain control characters\nRun 'preagent --help' for usage."
        );
    }
    for model in ["provider/model#variant", "provider/模型"] {
        let output = preagent(&[
            "run",
            "--dry-run",
            "--no-git",
            "--agent",
            "opencode",
            "--model",
            model,
            "Fix typo",
        ]);
        assert!(output.status.success());
        assert!(output.stderr.is_empty());
        let preview = String::from_utf8(output.stdout).unwrap();
        assert!(preview.contains(&format!("\"--model\" {model:?}")));
    }
}

#[test]
fn codex_none_effort_is_explicit_and_agent_specific() {
    let output = preagent(&[
        "run",
        "--dry-run",
        "--no-git",
        "--oss",
        "--local-provider",
        "ollama",
        "--model",
        "installed-model",
        "--effort",
        "none",
        "Fix README typo",
    ]);
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let stdout = String::from_utf8(output.stdout).unwrap();
    assert!(stdout.contains(r#""-c" "model_reasoning_effort=\"none\"""#));
    assert!(stdout.contains("No agent was started"));

    let default = preagent(&["run", "--dry-run", "--no-git", "Fix README typo"]);
    assert!(default.status.success());
    assert!(!String::from_utf8_lossy(&default.stdout).contains("model_reasoning_effort="));
    for agent in ["claude", "opencode"] {
        let rejected = preagent(&[
            "run",
            "--dry-run",
            "--agent",
            agent,
            "--effort",
            "none",
            "Fix README typo",
        ]);
        assert_eq!(rejected.status.code(), Some(2));
    }
}

#[test]
fn verbose_diagnostics_work_without_an_agent_or_model() {
    let scratch = Scratch::new();
    let output = Command::new(env!("CARGO_BIN_EXE_preagent"))
        .args(["doctor", "--verbose"])
        .env("PATH", &scratch.0)
        .output()
        .unwrap();
    assert!(output.status.success());
    let text = String::from_utf8(output.stdout).unwrap();
    assert!(text.contains("No native coding agent was detected"));
    assert!(text.contains("preagent quickstart"));
    assert!(text.contains("Ollama loopback:"));
    assert!(text.contains("no executable is launched"));

    let bad = preagent(&["doctor", "--json", "--verbose"]);
    assert_eq!(bad.status.code(), Some(2));
}

#[test]
fn native_agent_processes_preserve_arguments_cwd_stdio_and_exit_codes() {
    let scratch = Scratch::new();
    let stub = scratch
        .0
        .join(format!("codex{}", std::env::consts::EXE_SUFFIX));
    assert!(Command::new("rustc")
        .arg(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/support/agent_stub.rs"
        ))
        .arg("-o")
        .arg(&stub)
        .status()
        .unwrap()
        .success());
    for agent in ["claude", "opencode"] {
        std::fs::copy(
            &stub,
            scratch
                .0
                .join(format!("{agent}{}", std::env::consts::EXE_SUFFIX)),
        )
        .unwrap();
    }
    #[cfg(windows)]
    for agent in ["codex", "claude", "opencode"] {
        std::fs::write(
            scratch.0.join(format!("{agent}.cmd")),
            "@echo off\r\necho wrong-launcher > launched-batch.txt\r\n",
        )
        .unwrap();
    }
    let mut paths = vec![scratch.0.clone()];
    paths.extend(std::env::split_paths(
        &std::env::var_os("PATH").unwrap_or_default(),
    ));
    let path = std::env::join_paths(paths).unwrap();
    // Real child-process handoff, using only our isolated stubs.
    let policy = scratch.0.join("auto.policy");
    let task = "Fix authentication vulnerability with \"quoted\" text";
    for agent in ["codex", "claude"] {
        std::fs::write(&policy, format!("agent={agent}\nsimple_model=small\nsimple_effort=low\nstandard_model=middle\nstandard_effort=medium\ncomplex_model=large\ncomplex_effort=high\n")).unwrap();
        let file = policy.to_str().unwrap();
        let output = Command::new(env!("CARGO_BIN_EXE_preagent"))
            .args([
                "auto",
                "--policy",
                file,
                "--session",
                "existing session",
                "--no-git",
                "--",
                task,
            ])
            .env("PATH", &path)
            .env("PREAGENT_TEST_EXIT", "37")
            .current_dir(&scratch.0)
            .stdin(Stdio::null())
            .output()
            .unwrap();
        assert_eq!(output.status.code(), Some(37));
        let stdout = String::from_utf8(output.stdout).unwrap();
        let expected = if agent == "codex" {
            vec![
                "resume",
                "--model",
                "large",
                "-c",
                "model_reasoning_effort=\"high\"",
                "--",
                "existing session",
                task,
            ]
        } else {
            vec![
                "--resume",
                "existing session",
                "--model",
                "large",
                "--effort",
                "high",
                "--",
                task,
            ]
        };
        let args: Vec<_> = stdout.lines().filter(|s| s.starts_with("ARG ")).collect();
        assert_eq!(
            args,
            expected
                .iter()
                .map(|s| format!("ARG {s:?}"))
                .collect::<Vec<_>>()
        );
        assert!(stdout.contains(&format!("CWD {:?}", scratch.0.canonicalize().unwrap())));
        let preview = preagent(&[
            "auto",
            "--policy",
            file,
            "--dry-run",
            "--no-git",
            "Fix a README typo",
        ]);
        assert!(preview.status.success());
        assert!(String::from_utf8(preview.stdout)
            .unwrap()
            .contains("model small / effort low"));
        let invalid = preagent(&[
            "auto",
            "--policy",
            file,
            "--model",
            "override",
            "--dry-run",
            "x",
        ]);
        assert_eq!(invalid.status.code(), Some(2));
    }
    // New OpenCode auto session: use only the isolated native stub, no inference.
    std::fs::write(&policy, "agent=opencode\nsimple_model=example/small#fast\nstandard_model=example/middle\ncomplex_model=example/large#deep\n").unwrap();
    let task = "Fix authentication vulnerability\nwith \"quoted\" text";
    let output = Command::new(env!("CARGO_BIN_EXE_preagent"))
        .args([
            "auto",
            "--policy",
            policy.to_str().unwrap(),
            "--no-git",
            "--",
            task,
        ])
        .env("PATH", &path)
        .env("PREAGENT_TEST_EXIT", "37")
        .current_dir(&scratch.0)
        .stdin(Stdio::null())
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(37));
    let stdout = String::from_utf8(output.stdout).unwrap();
    let args: Vec<_> = stdout.lines().filter(|s| s.starts_with("ARG ")).collect();
    assert_eq!(
        args,
        ["mini", "--model", "example/large#deep", "--prompt", task]
            .iter()
            .map(|s| format!("ARG {s:?}"))
            .collect::<Vec<_>>()
    );

    let uncertain = "The worker occasionally runs twice. Find out why.";
    let prompts = [
        "  Fix \"登录\" 🦀\r\nsecond line & echo unsafe | %PATH% !x! $(whoami) `x` \\",
        "--help",
        r#"fix the \"quoted\" path C:\folder with spaces\"#,
        uncertain,
    ];
    for agent in ["codex", "claude", "opencode"] {
        for prompt in prompts {
            let mut command = Command::new(env!("CARGO_BIN_EXE_preagent"));
            command.args(["run", "--no-git", "--agent", agent, "--model", "test-model"]);
            if agent != "opencode" {
                command.args(["--effort", "high"]);
            }
            let mut child = command
                .args(["--", prompt])
                .env("PATH", &path)
                .env("PREAGENT_TEST_EXIT", "37")
                .current_dir(&scratch.0)
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .stderr(Stdio::piped())
                .spawn()
                .unwrap();
            child
                .stdin
                .take()
                .unwrap()
                .write_all(b"hello stdin\n")
                .unwrap();
            let output = child.wait_with_output().unwrap();
            assert_eq!(output.status.code(), Some(37));
            let stdout = String::from_utf8(output.stdout).unwrap();
            let mut arguments = vec!["--model".to_string(), "test-model".to_string()];
            if agent == "opencode" {
                arguments.insert(0, "mini".into());
                if prompt.starts_with('-') {
                    arguments.push(format!("--prompt={prompt}"));
                } else {
                    arguments.extend(["--prompt".into(), prompt.into()]);
                }
            } else {
                arguments.extend(if agent == "claude" {
                    vec!["--effort".into(), "high".into()]
                } else {
                    vec!["-c".into(), "model_reasoning_effort=\"high\"".into()]
                });
                arguments.push("--".into());
                arguments.push(prompt.into());
            }
            let received: Vec<_> = stdout
                .lines()
                .filter(|line| line.starts_with("ARG "))
                .collect();
            let expected: Vec<_> = arguments.iter().map(|arg| format!("ARG {arg:?}")).collect();
            assert_eq!(received, expected, "agent {agent}");
            assert!(stdout.contains(&format!("CWD {:?}", scratch.0.canonicalize().unwrap())));
            assert!(stdout.contains("STDIN \"hello stdin\\n\""));
            let stderr = String::from_utf8(output.stderr).unwrap();
            assert!(stderr.contains("STUB STDERR"));
            if prompt == uncertain {
                assert!(stderr.starts_with("Review recommended:"));
                assert!(stderr.contains("what triggers them"));
                let launch = stderr
                    .find("standard tier (provisional); launching")
                    .unwrap();
                assert!(launch < stderr.find("STUB STDERR").unwrap());
            }
        }
    }
    #[cfg(windows)]
    {
        let output = Command::new(env!("CARGO_BIN_EXE_preagent"))
            .args(["run", "--no-git", "test"])
            .env("PATH", &path)
            .env("PREAGENT_TEST_EXIT", "3010")
            .stdin(Stdio::null())
            .output()
            .unwrap();
        assert_eq!(output.status.code(), Some(3010));
    }
}

#[test]
fn git_metadata_handles_root_security_unicode_and_renames() {
    let scratch = Scratch::new();
    let git = |args: &[&str]| {
        let output = Command::new("git")
            .args(args)
            .current_dir(&scratch.0)
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
    };
    git(&["init", "--quiet"]);
    std::fs::create_dir(scratch.0.join("auth")).unwrap();
    std::fs::write(scratch.0.join("auth/登录.rs"), "initial").unwrap();
    std::fs::write(scratch.0.join("README.md"), "initial").unwrap();
    git(&["add", "."]);
    git(&[
        "-c",
        "user.name=Preagent Test",
        "-c",
        "user.email=test@example.invalid",
        "-c",
        "commit.gpgsign=false",
        "-c",
        "core.hooksPath=",
        "commit",
        "--quiet",
        "-m",
        "fixture",
    ]);
    git(&["mv", "auth/登录.rs", "auth/重命名.rs"]);
    std::fs::write(scratch.0.join("README.md"), "modified").unwrap();
    std::fs::write(scratch.0.join("untracked.txt"), "excluded").unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_preagent"))
        .args(["route", "--json", "Review these changes"])
        .current_dir(&scratch.0)
        .output()
        .unwrap();
    assert!(output.status.success());
    let stdout = String::from_utf8(output.stdout).unwrap();
    assert!(stdout.contains("\"is_repo\":true"));
    assert!(stdout.contains("\"changed_files\":2"));
    assert!(stdout.contains("\"tier\":\"complex\""));
    let output = Command::new(env!("CARGO_BIN_EXE_preagent"))
        .args(["route", "--json", "Fix README typo"])
        .current_dir(&scratch.0)
        .output()
        .unwrap();
    assert!(String::from_utf8(output.stdout)
        .unwrap()
        .contains("\"tier\":\"simple\""));
}

#[test]
fn absent_agents_and_invalid_slm_fail_usefully_without_network() {
    let scratch = Scratch::new();
    // A Windows npm shell shim must neither be executed nor reported as native.
    #[cfg(windows)]
    {
        std::fs::write(
            scratch.0.join("claude.cmd"),
            "@echo unexpected execution\r\n",
        )
        .unwrap();
        let output = Command::new(env!("CARGO_BIN_EXE_preagent"))
            .args(["doctor", "--json"])
            .env("PATH", &scratch.0)
            .current_dir(&scratch.0)
            .output()
            .unwrap();
        assert!(String::from_utf8(output.stdout)
            .unwrap()
            .contains("\"claude\":false"));
        let hints = Command::new(env!("CARGO_BIN_EXE_preagent"))
            .args(["doctor", "--verbose"])
            .env("PATH", &scratch.0)
            .output()
            .unwrap();
        assert!(hints.status.success());
        let help = String::from_utf8(hints.stdout).unwrap();
        assert!(help.contains("Claude Code found only as .cmd/.bat shims"));
    }
    let output = Command::new(env!("CARGO_BIN_EXE_preagent"))
        .args(["run", "--no-git", "--agent", "claude", "test"])
        .env("PATH", &scratch.0)
        .current_dir(&scratch.0)
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(1));
    assert!(String::from_utf8(output.stderr)
        .unwrap()
        .contains("failed to start claude"));
    let output = preagent(&[
        "route",
        "--no-git",
        "--json",
        "--slm",
        "bad?model",
        "--slm-always",
        "Fix authentication bug",
    ]);
    assert!(output.status.success());
    let stdout = String::from_utf8(output.stdout).unwrap();
    assert!(stdout.contains("\"slm_status\":\"unavailable\""));
    assert!(stdout.contains("\"slm_error\":\"invalid local model identifier\""));
    assert!(stdout.contains("\"recommended_tier\":\"complex\""));
}

#[test]
fn invalid_ollama_port_is_reported_consistently_without_breaking_rules() {
    let doctor = Command::new(env!("CARGO_BIN_EXE_preagent"))
        .args(["doctor", "--json"])
        .env("PREAGENT_OLLAMA_PORT", "not-a-port")
        .output()
        .unwrap();
    assert!(doctor.status.success());
    let doctor_json = String::from_utf8(doctor.stdout).unwrap();
    assert!(doctor_json.contains("\"ollama_loopback\":false"));
    assert!(doctor_json.contains("\"ollama_status\":\"invalid_configuration\""));

    let models = Command::new(env!("CARGO_BIN_EXE_preagent"))
        .args(["models", "--json"])
        .env("PREAGENT_OLLAMA_PORT", "not-a-port")
        .output()
        .unwrap();
    assert_eq!(models.status.code(), Some(1));
    assert!(models.stdout.is_empty());
    assert!(String::from_utf8_lossy(&models.stderr).contains("invalid configuration"));
    assert!(!String::from_utf8_lossy(&models.stderr).contains("Start your existing"));

    let route = Command::new(env!("CARGO_BIN_EXE_preagent"))
        .args([
            "route",
            "--no-git",
            "--json",
            "--slm",
            "installed-model",
            "--slm-always",
            "--slm-timeout",
            "2",
            "Fix a critical authentication vulnerability",
        ])
        .env("PREAGENT_OLLAMA_PORT", "not-a-port")
        .output()
        .unwrap();
    assert!(route.status.success());
    let route_json = String::from_utf8(route.stdout).unwrap();
    assert!(route_json.contains("\"slm_status\":\"unavailable\""));
    assert!(route_json.contains("\"slm_error\":\"invalid configuration"));
    assert!(route_json.contains("\"recommended_tier\":\"complex\""));

    let rules_only = Command::new(env!("CARGO_BIN_EXE_preagent"))
        .args(["route", "--no-git", "--json", "Fix README typo"])
        .env("PREAGENT_OLLAMA_PORT", "not-a-port")
        .output()
        .unwrap();
    assert!(rules_only.status.success());
    assert!(
        String::from_utf8_lossy(&rules_only.stdout).contains("\"slm_status\":\"not_requested\"")
    );
}

#[test]
fn cli_lists_models_via_loopback_without_loading_or_downloading_them() {
    let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let port = listener.local_addr().unwrap().port();
    let server = std::thread::spawn(move || {
        let mut stream = accept_mock_connection(listener);
        let request = read_mock_request(&mut stream);
        assert!(request.starts_with("GET /api/tags HTTP/1.1"));
        let json = r#"{"models":[{"name":"qwen2.5-coder:1.5b","details":{"format":"gguf"}}]}"#;
        let reply = format!(
            "HTTP/1.1 200 OK\r\nContent-Length: {}\r\n\r\n{}",
            json.len(),
            json
        );
        stream.write_all(reply.as_bytes()).unwrap();
    });
    let output = Command::new(env!("CARGO_BIN_EXE_preagent"))
        .args(["models", "--json"])
        .env("PREAGENT_OLLAMA_PORT", port.to_string())
        .output()
        .unwrap();
    server.join().unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let result = String::from_utf8(output.stdout).unwrap();
    assert!(result.contains(r#""provider":"ollama""#));
    assert!(result.contains(r#""models":["qwen2.5-coder:1.5b"]"#));
    assert!(result.contains(r#""model_count":1"#));
    assert!(result.contains(r#""offline_execution_verified":false"#));
}

fn accept_mock_connection(listener: TcpListener) -> TcpStream {
    listener.set_nonblocking(true).unwrap();
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        match listener.accept() {
            Ok((stream, _)) => {
                stream.set_nonblocking(false).unwrap();
                stream
                    .set_write_timeout(Some(Duration::from_secs(3)))
                    .unwrap();
                return stream;
            }
            Err(error) if error.kind() == ErrorKind::WouldBlock => {
                assert!(Instant::now() < deadline, "mock client did not connect");
                std::thread::sleep(Duration::from_millis(5));
            }
            Err(error) => panic!("mock accept failed: {error}"),
        }
    }
}

fn read_mock_request(stream: &mut TcpStream) -> String {
    const MAX_REQUEST: usize = 8192;
    let deadline = Instant::now() + Duration::from_secs(3);
    let mut request = Vec::new();
    let mut expected = None;
    let mut buffer = [0; 1024];
    loop {
        let remaining = deadline.saturating_duration_since(Instant::now());
        assert!(!remaining.is_zero(), "mock request timed out");
        stream.set_read_timeout(Some(remaining)).unwrap();
        let count = stream.read(&mut buffer).unwrap();
        assert!(count > 0, "client closed before sending a complete request");
        request.extend_from_slice(&buffer[..count]);
        assert!(request.len() <= MAX_REQUEST, "mock request too large");

        if expected.is_none() {
            if let Some(end) = request.windows(4).position(|bytes| bytes == b"\r\n\r\n") {
                let headers = std::str::from_utf8(&request[..end]).unwrap();
                let length = headers
                    .lines()
                    .skip(1)
                    .find_map(|line| {
                        let (name, value) = line.split_once(':')?;
                        name.eq_ignore_ascii_case("content-length")
                            .then(|| value.trim().parse::<usize>().unwrap())
                    })
                    .unwrap_or(0);
                assert!(length <= MAX_REQUEST - (end + 4), "mock body too large");
                expected = Some(end + 4 + length);
            }
        }
        if let Some(size) = expected {
            if request.len() >= size {
                assert_eq!(request.len(), size, "unexpected trailing request bytes");
                return String::from_utf8(request).unwrap();
            }
        }
    }
}

#[test]
fn slm_timeout_option_uses_local_inference_and_preserves_high_risk_rules() {
    let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let port = listener.local_addr().unwrap().port();
    let server = std::thread::spawn(move || {
        let mut stream = accept_mock_connection(listener);
        let request = read_mock_request(&mut stream);
        assert!(request.starts_with("POST /api/generate HTTP/1.1"));
        assert!(request.contains("\"model\":\"mock-model\""));
        let body = r#"{"response":"simple","done":true}"#;
        stream
            .write_all(
                format!(
                    "HTTP/1.1 200 OK\r\nContent-Length: {}\r\n\r\n{}",
                    body.len(),
                    body
                )
                .as_bytes(),
            )
            .unwrap();
    });
    let output = slm_route(port, "2");
    server.join().unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let report = String::from_utf8(output.stdout).unwrap();
    assert!(report.contains("\"slm_status\":\"evaluated\""));
    assert!(report.contains("\"slm_tier\":\"simple\""));
    assert!(report.contains("\"recommended_tier\":\"complex\""));
}

fn slm_route(port: u16, seconds: &str) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_preagent"))
        .args([
            "route",
            "--no-git",
            "--json",
            "--slm",
            "mock-model",
            "--slm-timeout",
            seconds,
            "--slm-always",
            "Fix a critical authentication vulnerability",
        ])
        .env("PREAGENT_OLLAMA_PORT", port.to_string())
        .output()
        .unwrap()
}

#[test]
fn cli_slm_timeout_expires_and_preserves_rules() {
    let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let port = listener.local_addr().unwrap().port();
    let server = std::thread::spawn(move || {
        let mut stream = accept_mock_connection(listener);
        assert!(read_mock_request(&mut stream).starts_with("POST /api/generate HTTP/1.1"));
        // Hold the response open until the client times out and closes the socket.
        stream
            .set_read_timeout(Some(Duration::from_secs(5)))
            .unwrap();
        let mut byte = [0];
        assert_eq!(
            stream
                .read(&mut byte)
                .expect("client did not close on timeout"),
            0
        );
    });
    let output = slm_route(port, "1");
    server.join().unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let report = String::from_utf8(output.stdout).unwrap();
    assert!(report.contains("\"slm_status\":\"unavailable\""));
    assert!(report.contains("local inference timed out after 1s while waiting for a response"));
    assert!(report.contains("\"slm_tier\":null"));
    assert!(report.contains("\"recommended_tier\":\"complex\""));
}

#[test]
fn rules_only_routing_does_not_connect_to_configured_ollama() {
    let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
    listener.set_nonblocking(true).unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_preagent"))
        .args(["route", "--no-git", "--json", "Fix README typo"])
        .env(
            "PREAGENT_OLLAMA_PORT",
            listener.local_addr().unwrap().port().to_string(),
        )
        .output()
        .unwrap();
    assert!(output.status.success());
    let report = String::from_utf8(output.stdout).unwrap();
    assert!(report.contains("\"slm_status\":\"not_requested\""));
    assert!(report.contains("\"recommended_tier\":\"simple\""));
    assert_eq!(listener.accept().unwrap_err().kind(), ErrorKind::WouldBlock);
}

#[test]
fn heldout_pilot_is_separate_from_smoke_and_has_no_agent_outcome() {
    let listing = preagent(&["heldout", "list", "--json"]);
    assert!(listing.status.success());
    let list = String::from_utf8(listing.stdout).unwrap();
    assert!(list.contains("\"suite\":\"heldout-v1\""));
    assert!(list.contains("itoa-decimal-pairs"));

    let output = preagent(&["heldout", "route", "--json"]);
    assert!(output.status.success());
    let route = String::from_utf8(output.stdout).unwrap();
    assert!(route.contains("\"task_correctness\":null"));
    assert!(route.contains("\"slm_model\":null"));
    assert!(route.contains("\"slm_status\":\"not_requested\""));

    let unknown = preagent(&["heldout", "prepare", "not-a-task", ".", "not-created"]);
    assert!(!unknown.status.success());
}

#[cfg(windows)]
#[test]
fn windows_rejects_batch_shims_without_a_native_executable() {
    let scratch = Scratch::new();
    for extension in ["cmd", "bat"] {
        std::fs::write(
            scratch.0.join(format!("codex.{extension}")),
            "@echo off\r\necho executed > launched-batch.txt\r\n",
        )
        .unwrap();
    }
    let output = Command::new(env!("CARGO_BIN_EXE_preagent"))
        .args(["run", "--no-git", "Fix bug & echo unsafe"])
        .env("PATH", &scratch.0)
        .current_dir(&scratch.0)
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(1));
    assert!(!scratch.0.join("launched-batch.txt").exists());
    assert!(String::from_utf8_lossy(&output.stderr).contains("native .exe not found on PATH"));
}

#[test]
fn resume_and_preset_dry_runs_are_explicit() {
    let scratch = Scratch::new();
    let preset = scratch.0.join("conserve.preagent");
    std::fs::write(
        &preset,
        "agent=codex\nmodel=selected-local\noss=true\nlocal_provider=ollama\neffort=none\n",
    )
    .unwrap();
    let path = preset.to_str().unwrap();
    let task = "  Fix \"login\"\r\nDo not change behavior.";
    let run = preagent(&["run", "--no-git", "--preset", path, "--dry-run", "--", task]);
    assert!(run.status.success());
    let text = String::from_utf8(run.stdout).unwrap();
    assert!(text.contains("selected-local"));
    assert!(text.contains(&format!("{task:?}")));
    assert!(text.contains("No agent was started"));
    assert_eq!(
        preagent(&[
            "run",
            "--preset",
            path,
            "--model",
            "conflicting",
            "--dry-run",
            "x"
        ])
        .status
        .code(),
        Some(2)
    );
    let r = preagent(&["resume", "--dry-run", "--last"]);
    assert!(r.status.success());
    assert!(String::from_utf8(r.stdout)
        .unwrap()
        .contains("codex \"resume\" \"--last\""));
    let r = preagent(&[
        "resume",
        "--agent",
        "claude",
        "--session",
        "session with spaces",
        "--dry-run",
    ]);
    assert!(r.status.success());
    assert!(String::from_utf8(r.stdout)
        .unwrap()
        .contains("claude \"--resume\" \"session with spaces\""));
    assert_eq!(
        preagent(&["resume", "--last", "--session", "id"])
            .status
            .code(),
        Some(2)
    );
    assert_eq!(
        preagent(&["resume", "--agent", "opencode", "--dry-run"])
            .status
            .code(),
        Some(2)
    );
    assert_eq!(
        preagent(&["resume", "--session", "--all", "--dry-run"])
            .status
            .code(),
        Some(2)
    );
    let review = preagent(&[
        "route",
        "--no-git",
        "--review",
        "--json",
        "Fix authentication bug",
    ]);
    assert!(review.status.success());
    assert!(String::from_utf8(review.stdout)
        .unwrap()
        .contains("\"prompt_review\":["));
}

#[cfg(feature = "mcp")]
#[test]
fn mcp_stdio_binary_is_read_only_and_supports_both_protocols() {
    let scratch = Scratch::new();
    let mut child = Command::new(env!("CARGO_BIN_EXE_preagent"))
        .arg("mcp")
        .current_dir(&scratch.0)
        .env("PATH", &scratch.0)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut stdin = child.stdin.take().unwrap();
    // Modern requests carry their own metadata. Retry the unsupported version
    // with a fresh ID before doing any legacy initialization.
    let requests = [
        r#"{"jsonrpc":"2.0","id":"bare","method":"server/discover"}"#,
        r#"{"jsonrpc":"2.0","id":"cold","method":"tools/list"}"#,
        r#"{"jsonrpc":"2.0","id":1,"method":"server/discover","params":{"_meta":{"io.modelcontextprotocol/protocolVersion":"2026-07-28","io.modelcontextprotocol/clientInfo":{"name":"fixture","version":"1"},"io.modelcontextprotocol/clientCapabilities":{}}}}"#,
        r#"{"jsonrpc":"2.0","id":2,"method":"tools/list","params":{"_meta":{"io.modelcontextprotocol/protocolVersion":"2026-07-28","io.modelcontextprotocol/clientInfo":{"name":"fixture","version":"1"},"io.modelcontextprotocol/clientCapabilities":{}}}}"#,
        r#"{"jsonrpc":"2.0","id":"unsupported","method":"tools/call","params":{"_meta":{"io.modelcontextprotocol/protocolVersion":"1900-01-01","io.modelcontextprotocol/clientInfo":{"name":"fixture","version":"1"},"io.modelcontextprotocol/clientCapabilities":{}},"name":"review_task","arguments":{"prompt":"Fix authentication vulnerability\nSYNTHETIC_MCP_SENTINEL","budget":"conserve"}}}"#,
        r#"{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"_meta":{"io.modelcontextprotocol/protocolVersion":"2026-07-28","io.modelcontextprotocol/clientInfo":{"name":"fixture","version":"1"},"io.modelcontextprotocol/clientCapabilities":{}},"name":"review_task","arguments":{"prompt":"Fix authentication vulnerability\nSYNTHETIC_MCP_SENTINEL","budget":"conserve"}}}"#,
        r#"{"jsonrpc":"2.0","method":"notifications/cancelled","params":{"requestId":3}}"#,
        r#"{"jsonrpc":"2.0","id":4,"method":"initialize","params":{"protocolVersion":"2025-11-25","capabilities":{},"clientInfo":{"name":"fixture","version":"1"}}}"#,
        r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#,
        r#"{"jsonrpc":"2.0","id":5,"method":"tools/list"}"#,
        r#"{"jsonrpc":"2.0","id":6,"method":"tools/call","params":{"name":"review_task","arguments":{"prompt":"Fix a README typo"}}}"#,
        r#"{"jsonrpc":"2.0","id":7,"method":"tools/call","params":{"name":"run","arguments":{"prompt":"command"}}}"#,
    ];
    for request in requests {
        writeln!(stdin, "{request}").unwrap();
    }
    drop(stdin);
    let output = child.wait_with_output().unwrap();
    assert!(output.status.success());
    assert!(output.stderr.is_empty());
    let mut lines: Vec<serde_json::Value> = String::from_utf8(output.stdout)
        .unwrap()
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    assert_eq!(lines.len(), 10);
    let bare = lines.remove(0);
    let cold = lines.remove(0);
    assert_eq!(bare["id"], "bare");
    assert_eq!(
        bare["result"]["supportedVersions"],
        lines[0]["result"]["supportedVersions"]
    );
    assert_eq!(cold["id"], "cold");
    assert_eq!(cold["error"]["code"], -32000);
    assert!(cold.get("result").is_none());
    let rejected = lines.remove(2);
    assert_eq!(rejected["id"], "unsupported");
    assert!(rejected.get("result").is_none());
    assert_eq!(rejected["error"]["code"], -32022);
    assert_eq!(rejected["error"]["data"]["requested"], "1900-01-01");
    assert_eq!(
        rejected["error"]["data"]["supported"],
        lines[0]["result"]["supportedVersions"]
    );
    assert!(!rejected.to_string().contains("SYNTHETIC_MCP_SENTINEL"));
    for (i, response) in lines.iter().take(3).enumerate() {
        assert_eq!(response["id"], i + 1);
        assert_eq!(response["result"]["resultType"], "complete");
    }
    assert_eq!(lines[0]["result"]["supportedVersions"][0], "2026-07-28");
    assert_eq!(lines[1]["result"]["tools"][0]["name"], "review_task");
    assert_eq!(lines[1]["result"]["tools"].as_array().unwrap().len(), 1);
    let report: serde_json::Value =
        serde_json::from_str(lines[2]["result"]["content"][0]["text"].as_str().unwrap()).unwrap();
    assert_eq!(report["tier"], "complex");
    assert_eq!(report["suggested_effort"], "high");
    assert_eq!(report["advisory_only"], true);
    for key in ["model_override", "provider_override"] {
        assert_eq!(report.get(key), Some(&serde_json::Value::Null));
    }
    assert_eq!(report["usage_balance_known"], false);
    assert_eq!(lines[3]["result"]["protocolVersion"], "2025-11-25");
    assert_eq!(lines[4]["result"]["tools"][0]["name"], "review_task");
    assert_eq!(lines[5]["result"]["isError"], false);
    assert_eq!(lines[6]["error"]["code"], -32602);
    assert_eq!(std::fs::read_dir(&scratch.0).unwrap().count(), 0);
}

#[cfg(not(feature = "mcp"))]
#[test]
fn minimal_build_reports_mcp_feature_disabled() {
    let out = preagent(&["mcp"]);
    assert_eq!(out.status.code(), Some(1));
    assert!(String::from_utf8(out.stderr)
        .unwrap()
        .contains("--features mcp"));
}

#[test]
fn auto_json_is_dry_run_only_and_does_not_echo_prompt_or_session() {
    let scratch = Scratch::new();
    let policy = scratch.0.join("machine.policy");
    std::fs::write(&policy, "agent=codex\nsimple_model=small\nsimple_effort=low\nstandard_model=middle\nstandard_effort=medium\ncomplex_model=large\ncomplex_effort=high\n").unwrap();
    let path = policy.to_str().unwrap();
    // Even a regression that accidentally attempts a launch must not find
    // a real coding agent on the host.
    let isolated = |args: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_preagent"))
            .args(args)
            .env("PATH", &scratch.0)
            .current_dir(&scratch.0)
            .stdin(Stdio::null())
            .output()
            .unwrap()
    };
    let task = "Fix authentication vulnerability\nSYNTHETIC_PRIVATE_PROMPT";
    let out = isolated(&[
        "auto",
        "--json",
        "--dry-run",
        "--no-git",
        "--policy",
        path,
        "--session",
        "SYNTHETIC_PRIVATE_SESSION",
        task,
    ]);
    assert!(out.status.success());
    assert!(out.stderr.is_empty());
    let text = String::from_utf8(out.stdout).unwrap();
    assert_preview_json(
        &text,
        r#"{"schema":1,"tier":"complex","uncertain":false,"agent":"codex","model":"large","effort":"high","mode":"resume","launched":false}"#,
    );

    let uncertain = isolated(&[
        "auto",
        "--json",
        "--dry-run",
        "--no-git",
        "--policy",
        path,
        "fix",
    ]);
    assert!(uncertain.status.success());
    assert_preview_json(
        &String::from_utf8(uncertain.stdout).unwrap(),
        r#"{"schema":1,"tier":"standard","uncertain":true,"agent":"codex","model":"middle","effort":"medium","mode":"new","launched":false}"#,
    );

    let rejected = isolated(&["auto", "--json", "--policy", path, task]);
    assert_eq!(rejected.status.code(), Some(2));
    assert!(rejected.stdout.is_empty());
    assert!(String::from_utf8(rejected.stderr)
        .unwrap()
        .contains("requires --dry-run"));

    // A caller can use stdin without ever exposing the prompt as an argument.
    std::fs::write(&policy, "agent=opencode\nsimple_model=example/small#fast\nstandard_model=example/middle\ncomplex_model=example/large#deep\n").unwrap();
    let mut child = Command::new(env!("CARGO_BIN_EXE_preagent"))
        .args([
            "auto",
            "--json",
            "--dry-run",
            "--no-git",
            "--policy",
            path,
            "--stdin",
        ])
        .env("PATH", &scratch.0)
        .current_dir(&scratch.0)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(task.as_bytes())
        .unwrap();
    let out = child.wait_with_output().unwrap();
    assert!(out.status.success());
    assert!(out.stderr.is_empty());
    let text = String::from_utf8(out.stdout).unwrap();
    assert_preview_json(
        &text,
        r#"{"schema":1,"tier":"complex","uncertain":false,"agent":"opencode","model":"example/large#deep","effort":null,"mode":"new","launched":false}"#,
    );

    std::fs::write(&policy, "agent=opencode\nsimple_model=bad\n").unwrap();
    let failed = isolated(&["auto", "--json", "--dry-run", "--policy", path, task]);
    assert_eq!(failed.status.code(), Some(2));
    assert!(failed.stdout.is_empty());
}

#[test]
fn opencode_auto_selects_native_variants_without_launching() {
    let scratch = Scratch::new();
    let policy = scratch.0.join("opencode.policy");
    let valid = "agent=opencode\nsimple_model=example/small#fast\nstandard_model=example/middle\ncomplex_model=example/large#deep\n";
    std::fs::write(&policy, valid).unwrap();
    let file = policy.to_str().unwrap();
    for (prompt, expected) in [
        ("Fix a README typo", "example/small#fast"),
        ("Add pagination to users API", "example/middle"),
        ("Fix authentication vulnerability", "example/large#deep"),
        (
            "Fix a README typo and resolve the worker deadlock",
            "example/large#deep",
        ),
        (
            "Fix a README typo and repair the worker crash",
            "example/middle",
        ),
    ] {
        let out = preagent(&["auto", "--policy", file, "--no-git", "--dry-run", prompt]);
        assert!(out.status.success());
        let text = String::from_utf8(out.stdout).unwrap();
        assert!(
            text.contains(&format!("opencode model {expected}")),
            "{text}"
        );
        assert!(
            text.contains(&format!(
                r#"opencode "mini" "--model" "{expected}" "--prompt" "{prompt}""#
            )),
            "{text}"
        );
        assert!(text.contains("No agent was started"));
    }
    let out = preagent(&[
        "auto",
        "--policy",
        file,
        "--no-git",
        "--dry-run",
        "--",
        "--help",
    ]);
    assert!(out.status.success());
    assert!(String::from_utf8(out.stdout)
        .unwrap()
        .contains(r#""--prompt=--help""#));

    let outdir = scratch.0.join("must-not-exist");
    for args in [
        vec![
            "auto",
            "--policy",
            file,
            "--session",
            "existing",
            "--dry-run",
            "Fix README typo",
        ],
        vec![
            "delegates",
            "--policy",
            file,
            "--output",
            outdir.to_str().unwrap(),
        ],
    ] {
        let out = preagent(&args);
        assert_eq!(out.status.code(), Some(2));
        assert!(!outdir.exists());
    }
    std::fs::write(
        &policy,
        valid.replace("example/large#deep", "other/large#deep"),
    )
    .unwrap();
    let out = preagent(&[
        "auto",
        "--policy",
        file,
        "--no-git",
        "--dry-run",
        "Fix authentication vulnerability",
    ]);
    assert_eq!(out.status.code(), Some(2));
    assert!(String::from_utf8(out.stderr)
        .unwrap()
        .contains("same provider"));
}

#[test]
fn delegation_exports_only_to_new_directory() {
    let scratch = Scratch::new();
    let policy = scratch.0.join("routing.policy");
    std::fs::write(&policy,"agent=codex\nsimple_model=small\nsimple_effort=low\nstandard_model=medium-model\nstandard_effort=medium\ncomplex_model=large\ncomplex_effort=high\n").unwrap();
    let outdir = scratch.0.join("export");
    let args = [
        "delegates",
        "--policy",
        policy.to_str().unwrap(),
        "--output",
        outdir.to_str().unwrap(),
    ];
    assert!(preagent(&args).status.success());
    assert_eq!(std::fs::read_dir(&outdir).unwrap().count(), 3);
    let path = outdir.join("preagent-complex.toml");
    let previous = std::fs::read_to_string(&path).unwrap();
    assert!(previous.contains("model = \"large\""));
    assert!(previous.contains("model_reasoning_effort = \"high\""));
    assert_eq!(preagent(&args).status.code(), Some(2));
    assert_eq!(std::fs::read_to_string(path).unwrap(), previous);
}
