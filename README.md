# preagent

An offline-first, open-source pre-agent for coding assistants.

**[Download the latest published release](https://github.com/MrPunyapal/preagent/releases/latest).**
Run `preagent` to write and review a task in the terminal, or use `preagent route`
for a local classification. The default build also includes the read-only
`preagent mcp` server. Suggested effort is advisory. To choose a model and
effort automatically, supply an explicit policy to `preagent auto`.
Optional local Ollama classification is experimental. No model is bundled.

## Principles

- Free and open source (Apache 2.0).
- Use Preagent inside your existing agent via MCP, or as a standalone terminal workspace. A dependency-free CLI-only build remains available.
- No model or API service is required for local task classification.
- Local classification without API keys, network calls, or telemetry.
- The developer's prompt is forwarded unchanged as a single process argument.
- No guessed model IDs, automatic provider changes, or hidden prompt rewrites. Automatic model selection is opt-in and restricted to an explicit user policy.
- Native Codex approvals, authentication, and sandbox configuration stay in control.
- Optional local inference remains opt-in; rules work without a model.

## Use inside your coding agent

Connect the local read-only MCP server, without launching a separate coding session:

```sh
codex mcp add preagent -- preagent mcp
claude mcp add --transport stdio preagent -- preagent mcp
```

Then ask: `Use Preagent to review this task before coding; conserve usage.`
It provides risk-aware effort and prompt guidance, plus a recommended configured subagent role, not direct main-model changes or actual balance estimates. For actual model switching with the next prompt, use `preagent auto`. See [setup instructions for Codex, Claude Code and OpenCode](docs/inside-agents.md) and the optional [portable agent skill](skills/preagent/SKILL.md).

## Standalone first run

Preagent is a local terminal app, not a hosted service. Start it with
`preagent` to open the workspace, or use a command such as `preagent route`.
No model, provider key or network access is needed for deterministic routing.

The examples assume `preagent` is on PATH. If you have just extracted the
verified release, run them from the extraction directory using `./preagent`
on Linux/macOS or `.\preagent.exe` in Windows PowerShell instead of
`preagent`.

```console
preagent
preagent quickstart
preagent doctor --verbose
preagent route "Fix the failing login test"
preagent run --dry-run "Fix the failing login test"
```

With the default TUI-enabled build, bare `preagent` opens the local task
workspace and never launches an agent until you review and confirm a handoff.
The other commands above do not launch an AI coding agent, and `route`
contacts no provider unless you explicitly opt into `--slm`. Use
`preagent --help` or `preagent help run` for command-line usage. A real
`preagent run` **does** launch the chosen coding agent, which might use paid
services depending on its own configuration.

**Install without Rust:** choose your platform archive and matching SHA-256 file
from the [latest release](https://github.com/MrPunyapal/preagent/releases/latest).
Choose Windows x64, Linux x64 or macOS ARM64. The archive name includes the release version.

Verify the checksum before extracting or running the executable. No installer,
Rust toolchain or global configuration is required. Release archives contain
only the executable; see the online
[platform-by-platform getting-started guide](docs/getting-started.md).

## Build

The default build opens the interactive terminal workspace when run without
a command:

```powershell
cargo run --release --locked
```

Type or paste a task and press **Enter** to analyze it. **F4** opens it in
the editor named by `VISUAL`, then `EDITOR`, or a terminal editor
(`notepad.exe` on Windows and `vi` elsewhere). Preagent invokes the editor
directly without a shell and uses a temporary task file that it removes
when the editor closes. **Tab** switches agents, **F2** cycles the explicit
effort override, and **F3** adds a line. **F5** opens the exact argument
preview and **F6** confirms the handoff. The selected agent takes over the
terminal and uses its own provider settings. Use **Esc** to return from the
launch review or exit the workspace. Use **Page Up** and **Page Down** to
inspect long results. The workspace needs at least 44 columns and 16 rows.
Set `NO_COLOR=1` to use your terminal's colors. For plain text, run
`preagent route --review "Fix the failing login test"`.

The default build includes the terminal and MCP features. To build the minimal
CLI-only binary, use `cargo build --release --locked --no-default-features`.
To build only CLI + MCP, use `cargo build --release --locked --no-default-features --features mcp`.
The `route`, `run`, `doctor`, and other command-line commands remain available
in either build.

Install Rust 1.74+ and Cargo. Build and test with:

    cargo build --release
    cargo test --all-targets --locked

## Usage

Automatically choose a configured model and effort **before** sending a new prompt. For OpenCode, use native model variants instead of effort keys. Use a single trusted policy file with your available models:

```ini
agent=codex
simple_model=YOUR_SMALL_MODEL
simple_effort=low
standard_model=YOUR_EVERYDAY_MODEL
standard_effort=medium
complex_model=YOUR_STRONG_MODEL
complex_effort=high
```

```sh
preagent auto --policy routing.preagent --dry-run "Fix the README typo"
preagent auto --policy routing.preagent --dry-run "Fix README typo"
preagent auto --policy routing.preagent --session SESSION_ID --dry-run "Fix authentication"
preagent delegates --policy routing.preagent --output preagent-agents
```

The four-word prompt selects the simple tier. The three-word version is
flagged as uncertain because it has fewer than four words. For this simple
task, `auto` deliberately selects the standard model and effort instead.

Remove `--dry-run` to launch the native agent with the chosen model and effort. A session ID resumes that existing idle Codex or Claude chat with the original prompt. It does not intercept future prompts typed directly into the native UI. The user controls the provider, available models and billing. Uncertain low-tier tasks use the standard tier instead. [Read the configuration and in-chat delegation guide](docs/inside-agents.md).

For a new OpenCode session, supply all three model IDs from one provider with
optional native variants (`provider/model#variant`) and no effort keys. Use
`--dry-run` to review the selection; OpenCode policies do not support
`--session` or `delegates`. See the [OpenCode policy example](docs/inside-agents.md#actual-automatic-switching-next-native-turn).

Resume a prior native session without changing its provider or reading transcripts:

```sh
preagent resume --dry-run
preagent resume --last
preagent resume --agent claude --session 'session name' --dry-run
```

Use an explicit local preset file, for example `conserve.preagent`:

```ini
agent=codex
oss=true
local_provider=ollama
model=YOUR_INSTALLED_MODEL
effort=none
```

```sh
preagent run --preset conserve.preagent --dry-run "Fix the login test"
preagent tui --preset conserve.preagent
preagent route --review --json --no-git "Fix the login test"
```

Presets are never discovered automatically. All values are user-owned, unknown or duplicate keys fail, and preset flags cannot be mixed with explicit agent configuration. Prompt review is advisory and does not rewrite the task.

Pipe a multiline prompt into the classifier or an installed agent without
shell interpolation or changing its whitespace:

    cat task.txt | preagent route --stdin --no-git
    cat task.txt | preagent run --stdin --dry-run

PowerShell users can use `Get-Content -Raw task.txt | preagent route --stdin`.
Prompts from standard input are opt-in, must be valid UTF-8 and are limited to
1 MiB. For interactive agent sessions, prefer a prompt file instead:

    preagent run --prompt-file task.txt
    preagent route --prompt-file task.txt --json

File input preserves the original UTF-8 prompt without consuming terminal
stdin. Both prompt sources have the same 1 MiB limit and cannot be combined
with a positional prompt or each other. Without `--stdin`, the normal
`run` command inherits stdin for the native agent.


Classify a request with no AI service:

    cargo run -- route "Fix authentication redirect"
    cargo run -- route --no-git --json "Fix README typo"
    cargo run -- eval
    cargo run -- doctor
    cargo run -- models
    cargo run -- models --json

The models command reads only the local Ollama /api/tags endpoint. It does
not download or execute models, and listed names do not prove that a model
runs offline, supports tools, or has a particular license.

Use an already installed local Ollama model to analyze uncertain prompts:

    cargo run -- route --slm qwen3.5:2b "Help with this problem"

Inference uses one total 60-second deadline by default. For a slow local
runtime, set a bounded timeout explicitly (1–300 seconds):

    cargo run -- route --slm qwen3.5:2b --slm-timeout 120 "Help with this problem"

Force local SLM comparison even when rules are certain:

    cargo run -- route --slm qwen3.5:2b --slm-always "Fix README typo"

The optional SLM connects only to 127.0.0.1:11434. Set
PREAGENT_OLLAMA_PORT to choose another loopback port. It never downloads
models, requests paid services, or contacts external hosts. A local runtime
and an already installed model are required. Failures preserve the
deterministic decision and model suggestions cannot downgrade a higher-risk
rules-based tier. The optional SLM suggestion does not automatically override the Codex
model or reasoning effort. The separate `auto` command uses only the deterministic rules and explicit user policy.

Preview the Codex command without launching it:

    cargo run -- run --dry-run "Fix authentication redirect"

Launch the installed Codex CLI with the unmodified prompt:

    cargo run -- run "Fix authentication redirect"

Or launch installed Claude Code or OpenCode, using the same original prompt:

    cargo run -- run --agent claude "Fix authentication redirect"
    cargo run -- run --agent opencode "Fix authentication redirect"

Claude Code uses its native interactive CLI; OpenCode uses the officially
documented mini TUI with its initial prompt. Models are passed only when
explicitly selected, and agent-specific arguments are validated. No new
provider authentication or API credentials are requested by Preagent.

On Windows, install a native agent `.exe` on PATH. Shell-only `.cmd`/`.bat`
launchers (including some npm shims) are not launched; Preagent resolves a
native `.exe` explicitly before execution and never routes
your prompt through a shell. `doctor` checks for native executables.
Effort support depends on the selected agent version and model; an accepted
Preagent label does not guarantee the provider supports that level.

Ask Codex to use an Ollama-hosted open model that you have downloaded
and verified as local and tool-capable:

    cargo run -- run --oss --local-provider ollama --model YOUR_LOCAL_MODEL "Fix bug"

Explicitly select an available model or effort if needed:

    cargo run -- run --model YOUR_AVAILABLE_MODEL --effort medium "Fix bug"

The preagent does not install Codex or Ollama and needs no credentials for
routing. Cloud Codex execution may require paid access. The --oss flag
supports a fully local path when the selected provider and model are
actually running on your computer; some runtimes also expose cloud models.

On the Windows validation machine, Codex CLI 0.154.0 with Ollama 0.32.5 and
`qwen2.5-coder:1.5b` completed an interactive prompt-file session with explicit
`--effort none`. Codex's default thinking request and `--effort low` were
rejected by that model. For this tested combination, use:

    preagent run --oss --local-provider ollama --model qwen2.5-coder:1.5b --effort none --prompt-file task.txt

`none` is a Codex-only effort override; Preagent never applies it
automatically. The session verified prompt input, terminal interaction and
cancellation, without testing coding-task performance. Codex still logged an
Ollama model-list metadata warning; verify other agent/runtime versions and
models before relying on them.

## Router behavior

The baseline reads the prompt and a bounded list of Git tracked changed-file
names (no source-file contents). It reports intent, heuristic tier, suggested
effort, and reasons. Suggested effort is never applied automatically.
If the rules flag uncertainty, the text output puts a review notice before
the provisional tier and effort. Check the task's scope and impact before
choosing how much reasoning effort to use. JSON reports the flag as
`uncertain`.
For recognized symptoms in uncertain requests, the review notice suggests
what to investigate. For example, if a job runs twice, check the trigger
and whether the duplicate run repeats any side effects.
The launch message prints the review notice and hint before starting an
agent. `route --json` exposes the hint as `investigation_hint`, with
`null` when there is no specific guidance.
Reports of unexpected duplicate runs or work that stops partway through
can get a provisional standard tier for investigation. Recognized risk
signals can still raise the tier.
Explicit typo or spelling edits limited to database migration help text or
documentation can stay simple. Requests to change or run a migration still
receive the migration risk signal.
Unrelated Git changes do not change route complexity. Pass --no-git to
disable Git inspection.

Heuristics are not calibrated confidence scores; please do not treat the
output as a verified measure of model capability.

## Offline diagnostics

Run `preagent doctor` for local availability, `preagent doctor --verbose`
for actionable next steps, or `preagent doctor --json` for stable machine-readable
fields. Detection inspects executable files on PATH (on Windows, `.exe` only)
and a local Ollama TCP port. It does **not** launch agents, check credentials,
download models, or contact cloud services. Missing Ollama does not prevent
rules-only routing.

If an agent is missing, install its *native executable* and ensure it is on
PATH. On Windows, `.cmd`/`.bat` and PowerShell shims alone are insufficient
by design. `preagent run --dry-run` works even without an agent. For native
agent/model errors, consult that agent's help or runtime documentation.

## Separate held-out evaluation pilot

Four frozen regression-repair tasks from permissively licensed Rust projects
are defined in [evals/heldout](evals/heldout/README.md). These cases are
**not** part of the legacy 45-case smoke corpus. Human complexity labels
are not coding-task success measures.

    cargo run -- heldout list
    cargo run -- heldout route --json
    cargo run -- heldout route --json --slm qwen2.5-coder:1.5b

The SLM command requires a locally installed model and a running Ollama.
Neither command runs a coding agent or downloads models.

Prepare a disposable local fixture from an existing pinned checkout, then
grade it using hidden acceptance tests injected in a temporary snapshot:

    cargo run -- heldout prepare itoa-decimal-pairs ../itoa ../scratch-itoa
    cargo run -- heldout grade itoa-decimal-pairs ../scratch-itoa

The source checkout must be at the commit recorded in the manifest, and the
output must not exist. Grading uses cargo test --offline and leaves the
candidate unchanged. Verify that the seeded fixture fails and the clean
upstream baseline passes before attributing a passing result to agent work.
See the task README for the full procedure.

## Offline CLI compatibility

These commands return one JSON object on success. Read fields by name and
allow additional fields. The tier names are `simple`, `standard` and `complex`.

| Command | Output contract |
| --- | --- |
| `route --json --no-git` | Advisory strings `intent`, `tier`, `recommended_tier`, `suggested_effort`; integers `heuristic_score`, `changed_files`; booleans `is_repo`, `uncertain`; string array `reasons`; nullable string `investigation_hint`. With rules alone, `recommended_tier` equals `tier`, `slm_status` is `not_requested`, and `model_override`, `slm_tier` and `slm_error` are null. |
| `auto --policy FILE --dry-run --json --no-git` | Integer `schema` (1), strings `tier`, `agent`, `model`, `mode` (`new` or `resume`), string `effort` (null for OpenCode), booleans `uncertain` and `launched` (false). The explicit policy supplies the selection. Uncertain simple tasks use the standard tier. |

Neither command launches an agent or requests inference. The preview omits
the prompt, session ID and native arguments. Invalid options exit 2 with
a diagnostic on stderr and no JSON on stdout. Experimental SLM, held-out
evaluation and in-session integrations are outside this contract.

## Routing smoke corpus

Run `preagent eval` to classify the checked-in labeled scenarios in
`evals/baseline.tsv`. The report includes per-tier accuracy and mismatches.
The initial labels are human-authored expectations, not independently proven
best model choices. This is a **regression smoke corpus**, not evidence that
any paid model or local SLM will solve the corresponding coding tasks. We will
use separate held-out tasks for future comparative benchmarks.

## Roadmap

See [Development roadmap](docs/roadmap.md).

## Development

GitHub Actions runs formatting, Clippy, unit tests, integration tests, and
release builds on Windows, Linux and macOS.

    cargo fmt --all --check
    cargo clippy --all-targets -- -D warnings
    cargo test --all-targets --locked

## License

Apache License 2.0. See [LICENSE](LICENSE).


## CI binaries and releases

The [latest release](https://github.com/MrPunyapal/preagent/releases/latest)
includes platform archives and matching SHA-256 checksums.
The binaries are not code-signed or notarized. Install native coding agents
separately if you want to use `run`.

For development builds, use a successful [main CI run](https://github.com/MrPunyapal/preagent/actions/workflows/ci.yml).
CI artifact ZIPs contain the standalone executable, archive and checksum;
they are not published releases.

The tag-triggered release workflow is designed to validate version metadata,
all three platform archives and checksums before publishing.
See the [changelog](CHANGELOG.md) for release history and limitations.
