# Get started with Preagent

Preagent is a free, offline-first CLI. Its default rules-based classifier
needs no model, account, paid API, background service or telemetry.
The `run`, `auto` and `resume` commands can launch an external coding agent
unless you pass `--dry-run`. The agent may use
a cloud account, paid service or local model depending on *its* configuration.

## 1. Download and verify the standalone executable

Open the [latest release](https://github.com/MrPunyapal/preagent/releases/latest)
and download the archive for your platform **and** its matching `.sha256` sidecar.
The examples use the v0.4.1 naming convention. If that version has not yet
been published, use the available release; match the filenames to your download.

| Platform | Archive | Executable |
| --- | --- | --- |
| Windows x64 | `preagent-v0.4.1-Windows-X64.tar.gz` | `preagent.exe` |
| Linux x64 | `preagent-v0.4.1-Linux-X64.tar.gz` | `preagent` |
| macOS ARM64 | `preagent-v0.4.1-macOS-ARM64.tar.gz` | `preagent` |

Save both files in a fresh directory. Verify the checksum **before** extracting
or running the executable. Binaries are not code-signed or notarized. Windows
ARM64, Linux ARM64 and Intel macOS do not have published native binaries.

For development builds only, select a successful [main CI run](https://github.com/MrPunyapal/preagent/actions/workflows/ci.yml)
and download the matching platform artifact ZIP. Extract the ZIP first, then
verify the archive and sidecar inside it using the same steps.

For **Linux**, run in the folder containing the downloaded archive and checksum:

```sh
sha256sum -c preagent-v0.4.1-Linux-X64.tar.gz.sha256 &&
  tar -xzf preagent-v0.4.1-Linux-X64.tar.gz &&
  chmod +x preagent &&
  ./preagent --version &&
  ./preagent doctor
```

For **macOS ARM64**:

```sh
shasum -a 256 -c preagent-v0.4.1-macOS-ARM64.tar.gz.sha256 &&
  tar -xzf preagent-v0.4.1-macOS-ARM64.tar.gz &&
  chmod +x preagent &&
  ./preagent --version &&
  ./preagent doctor
```

For **Windows PowerShell**:

```powershell
$ErrorActionPreference = "Stop"
$archive = "preagent-v0.4.1-Windows-X64.tar.gz"
$sidecar = (Get-Content -Raw -LiteralPath "$archive.sha256").TrimEnd()
$expected = "^(?<hash>[a-f0-9]{64}) [ *]" + [regex]::Escape($archive) + "$"
if ($sidecar -cnotmatch $expected) { throw "Invalid SHA-256 sidecar" }
$hash = $Matches['hash']
$actual = (Get-FileHash -Algorithm SHA256 -LiteralPath $archive).Hash
if ($hash -ine $actual) { throw "SHA-256 checksum mismatch" }
tar -xzf $archive
if ($LASTEXITCODE -ne 0) { throw "Archive extraction failed" }
.\preagent.exe --version
.\preagent.exe doctor
```

You can use the binary without installing anything. The remaining examples
assume `preagent` is on PATH. If you are still in the extraction directory,
replace the first word of each command with `./preagent` (Linux/macOS) or
`.\preagent.exe` (Windows PowerShell). From a different directory, use the
full path to the verified executable instead.

To call `preagent` from any directory, manually put the verified executable
in a directory on your **user** PATH; no administrator privileges or system
installer are required.

The archive contains only the executable. The `docs/getting-started.md`
mentioned in CLI help is in the repository, not in the archive. Open the
[online guide](https://github.com/MrPunyapal/preagent/blob/main/docs/getting-started.md)
when needed.

To build from source instead, use Rust 1.74+:

```sh
cargo build --release --locked
cargo test --all-targets --locked
```

## 2. Learn the workflow safely

Run `preagent` or `preagent tui` in an interactive terminal. Type a task and
press **Enter** for local advice. **F5** opens the argument preview. Press
**Esc** to go back, then **Esc** again to quit. **F6** in review starts the
selected agent. Suggested effort stays separate from any **F2** override.

For the command line, try these examples.

```sh
preagent quickstart
preagent help route
preagent help run
preagent doctor --verbose
preagent route "Fix the failing login test"
preagent run --dry-run "Fix the failing login test"
```

None of these commands launch an AI coding agent. Without `--slm`, the
`route` command does not request any model inference. `run --dry-run`
prints the **full original prompt** as a quoted argument; do not publicly
share dry-run output containing secrets or private prompts.

## 3. Run a real coding agent

Install and configure a supported coding agent separately. Codex is the
default; only the user's explicit model and effort options are forwarded.

```sh
preagent run "Fix the failing login test"
preagent run --agent claude "Refactor the request validator"
preagent run --agent opencode "Add a regression test"
```

A real `run` starts that agent, whose own configuration controls billing,
permissions, sandboxing and authentication. `doctor` checks PATH presence,
not whether a native agent is functional or authorized.

To preserve an exact Unicode, multiline or quoted prompt and **keep terminal
stdin available** for an interactive session:

```sh
preagent run --prompt-file task.txt
```

For a piped prompt (stdin is consumed until EOF), use:

```sh
preagent route --stdin < task.txt
```

Both sources accept UTF-8 text up to 1 MiB. On Windows PowerShell, prefer
`--prompt-file` for exact newline and Unicode preservation independent
of shell pipeline encoding.

## 4. Optional local Ollama (experimental)

If you already installed and started Ollama, and already have a compatible
model, you may explicitly opt into local model listing and classification:

```sh
preagent models
preagent route --slm YOUR_INSTALLED_MODEL "Investigate an issue"
preagent route --slm YOUR_INSTALLED_MODEL --slm-timeout 120 "Investigate an issue"
preagent run --dry-run --oss --local-provider ollama --model YOUR_INSTALLED_MODEL --prompt-file task.txt
```

The existing 60-second total inference deadline can be overridden with
`--slm-timeout` from 1 to 300 seconds. Model discovery still uses a
separate 5-second limit. If inference fails or times out, Preagent reports the
reason and keeps the deterministic rules-based route. Use `preagent doctor`
to distinguish an invalid `PREAGENT_OLLAMA_PORT` from an unreachable local
Ollama service; an Ollama TCP response does not prove a model can generate.

`doctor --json` keeps the `ollama_loopback` boolean and adds `ollama_status`:

- `invalid_configuration`: the port is invalid and no connection was attempted.
- `unreachable`: the TCP probe failed.
- `reachable`: the TCP probe succeeded. Model discovery and generation are untested.

`ollama_loopback` is true only when `ollama_status` is `reachable`.

After checking that your installed model is compatible with your chosen
native coding agent, you can remove `--dry-run` to launch the agent.
Preagent does not download models or silently choose a provider.

For the **specific** tested Windows combination of Codex CLI 0.154.0,
Ollama 0.32.5 and `qwen2.5-coder:1.5b`, successful interactive execution
required explicitly adding `--effort none`. Default/low reasoning requests
failed with a model compatibility error; the Codex/Ollama metadata warning
remained. This successful session was on 2026-11-16; later generation on
Ollama 0.40.16 timed out during runner startup. Current interactive local
execution remains unverified. See [Windows validation](windows-validation.md).

## Troubleshooting

| Problem | Recommended action |
| --- | --- |
| Unknown command, option or effort | Run `preagent --help` or `preagent help run`. |
| No coding agent detected | Run `preagent doctor --verbose`; install the native agent and check PATH. |
| Windows native `.exe` missing | A `.cmd`, `.bat` or `.ps1` shim is not a safe substitute. |
| Ollama loopback unavailable | Start your *existing* local Ollama server, or use the default rules-only router. |
| Agent/model rejects a reasoning effort | Verify supported effort levels with the native agent; no override is applied by default. |
| Prompt-file UTF-8 error | Save the file as UTF-8 and use `--prompt-file` instead of shell piping. |
| Agent loses interactive input | Prefer `--prompt-file`, which does not consume terminal stdin. |

No telemetry, paid APIs, model downloads, hidden prompt rewrites, or
automatic provider/model selection are introduced by these instructions.
