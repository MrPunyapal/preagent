# v0.1.0 release and validation record

**Status: [published](https://github.com/MrPunyapal/preagent/releases/tag/v0.1.0)**
(2026-11-28 UTC). The annotated tag points to commit
`9f96f7926cc7bffd0c0ffe18b31c6e9c7346e096`.

## Publication and post-release checks

- [x] [CI run 46183717838](https://github.com/MrPunyapal/preagent/actions/runs/46183717838)
      passed Windows, Linux, macOS and Rust 1.74 for the released commit.
- [x] Three platform archives and three SHA-256 sidecars published manually
      from that successful CI run. The publication handoff reports matching
      GitHub SHA-256 digests for all six uploaded files.
- [x] Confirmed the release and six assets exist, and the tag targets the released commit.
- [x] Fresh public downloads of all six files matched GitHub's sizes and
      SHA-256 digests. All three archive sidecars and contents passed
      verification. The extracted Windows executable passed first-run checks.
      See [Windows validation](windows-validation.md#public-asset-verification-2026-11-30)
      for the download-host timeout and retry details.

The [tag-triggered workflow](https://github.com/MrPunyapal/preagent/actions/runs/46184032552)
failed in the Windows `Verify release tag` step because Bash-style
`$GITHUB_REF_NAME` was evaluated by PowerShell. Linux and macOS release
builds passed; the publish job was skipped. The release was then published
manually, without moving the tag or replacing its CI-built binaries.
Post-release maintenance explicitly selects Bash for that matrix step and
adds a non-publishing check in regular CI. The corrected tagged publication
workflow has not been rerun; no new tag is required for this maintenance.

## Local inference reliability follow-up (2026-11-29)

This follow-up makes the existing 60-second inference deadline configurable
with `--slm-timeout` (1–300 seconds) and adds consistent
`PREAGENT_OLLAMA_PORT` validation across `doctor`, `models`,
and inference, and more actionable distinction between configuration,
connection, timeout, HTTP status, and malformed-response errors. Rules-only
routing remains available when local inference fails. Local validation and the
runtime diagnosis are recorded in the
[Windows validation report](windows-validation.md#local-inference-reliability-follow-up-2026-11-29).
The [released-commit CI run](https://github.com/MrPunyapal/preagent/actions/runs/46183717838)
passed all four platform/MSRV jobs.
The run links in the historical sections below apply to their stated commits.

## Follow-up validation (2026-11-28)

The local UX/DX checks found and corrected a global-help synopsis omission for
`doctor --verbose`; regression coverage now checks global help and invalid
UTF-8 prompt sources. Local formatting, Clippy, tests, release build, and
release-script checks pass on the updated checkout. [CI run 46174454424](https://github.com/MrPunyapal/preagent/actions/runs/46174454424)
passed Rust 1.74 and Windows, Linux, and macOS on commit `68e6ac1`. The
Windows archive checksum and corrected standalone executable are verified in
the
[Windows validation report](windows-validation.md#uxdx-and-current-runtime-revalidation-2026-11-28);
this result predates publication.

The installed Ollama 0.40.16 tags endpoint responded, but local generation
timed out both through Ollama directly and through Preagent's optional SLM
path. Preagent preserved its rules-based route. A read-only Codex `exec` was
refused by Codex's existing project-trust check; that check was not bypassed.
The last successful interactive Codex session remains the 2026-11-16 check
with Ollama 0.32.5. Current Ollama SLM and interactive local-provider execution
are therefore not reverified; they remain experimental and must not be
described as a v0.1.0 performance benefit. The offline rules router and the
other release checks remain independently validated.

## Core scope

Version `0.1.0` is an offline-first routing and execution **preview**.
Rules-based classification, advisory effort tiers, opt-in Ollama classification,
local model-name listing, explicit native agent launchers, and diagnostics are
in scope. The CLI forwards the original prompt without a shell. Prompt-file
input allows the agent to retain terminal stdin; piped stdin is also supported.

Neither automatic model selection nor automatic prompt enhancement is part
of this first version. The program must not imply otherwise. Rules/SLM
agreement with hand-authored labels does not establish coding-task success.

## Verified before tagging

The UX/DX pass adds safe first-run and scoped help commands, detailed
diagnostics, missing-launcher guidance, and an
[installation/troubleshooting guide](getting-started.md). The released commit passed cross-platform CI. The real interactive
Windows session reported below is **historical evidence from 2026-11-16**,
not a newly repeated interactive session on the UX/DX commit.

- [x] Apache-2.0 license, Rust package metadata, security/contribution docs.
- [x] Pinned dependency-free core and offline routing without API keys.
- [x] Integration tests for prompt boundaries, native launch argument
      construction, exit codes and Windows Git metadata.
- [x] Cross-platform test, lint, formatting and release binary builds in CI.
- [x] Minimum supported Rust 1.74 CI test.
- [x] Local Windows build, routing, Ollama and Codex flag checks documented
      in `docs/windows-validation.md` (2026-11-16 follow-up).
- [x] Separate experimental evaluation controls with verified green/red
      regression fixtures. Do not mistake these for agent success.
- [x] Automated rejection of a release tag mismatched with Cargo.toml or
      Cargo.lock, plus missing or tampered archive checksums.
- [x] Production-style release archive packaging exercised in regular
      Windows, Linux and macOS CI.
- [x] Rust 1.74 and Windows/Linux/macOS CI jobs, including UX/DX tests,
      passed on code/docs commit `13720dc` ([run 46132066849](https://github.com/MrPunyapal/preagent/actions/runs/46132066849)).
      The released-commit CI result is recorded above.

## Historical candidate checks

- [x] On the earlier candidate code (2026-11-16), test a **real interactive Codex session**
      using the installed Codex CLI and an explicitly approved available
      model/provider. No unexpected paid API charges.
- [x] Verify `run --prompt-file` with an actual interactive coding agent,
      including Ctrl+C, working directory, terminal I/O and exit status.
- [x] Reconfirm the latest native Windows artifact and local Ollama routing
      fallback on 2026-11-16.
- [x] Check installed Claude Code and OpenCode executables. Claude is absent;
      OpenCode is available only as a PowerShell script shim, so both remain
      unverified as native agent launches.
- [x] Extract the latest Windows archive, verify its SHA-256 checksum and
      smoke-test its executable.
- [x] Review the v0.1.0 tag candidate and release notes. Document the known
      Codex/Ollama/model compatibility limit and its explicit workaround.

Codex CLI 0.154.0 with Ollama 0.32.5 and installed `qwen2.5-coder:1.5b`
completed the native and Preagent interactive smoke sessions with explicit
`--effort none`. The prompt-file session displayed the original multiline
Unicode prompt, answered a second prompt entered through terminal stdin,
cancelled an active turn on Ctrl+C, and exited with code 0 after another
Ctrl+C. The sentinel file was unchanged, and no test agent process remained.
This validates interactive launch and I/O, not coding-task success. See the
[2026-11-16 Windows validation update](windows-validation.md#release-candidate-validation-2026-11-16).

That model rejects the default thinking request and explicit `low` effort.
Codex still reports an Ollama model-list response-shape warning and uses
fallback model metadata. Other model/runtime combinations remain unverified.
Claude Code and native OpenCode were unavailable; their launchers have only
stub coverage on this machine. No model download or paid model was needed.

Current interactive Ollama execution remains unverified, as documented above.
The published rules-based preview does not depend on Ollama.

## Procedure for future releases (not v0.1.0)

1. Confirm clean main and a green CI run on the exact commit.
2. Verify `cargo fmt --all --check`, `cargo clippy --all-targets -- -D
   warnings`, `cargo test --all-targets --locked`, and native smoke tests.
3. Check `node scripts/release-check.cjs tag vVERSION` using the intended
   future version. Version must match Cargo.toml and Cargo.lock.
4. Review the checklist and release notes. Only after explicit authorization,
   push a new, version-matching annotated tag. Never move or recreate v0.1.0.
5. The tagged Release workflow repeats format/lint/tests, native binary
   smoke tests and archive packaging on Windows, Linux and macOS. Its publish
   job checks exactly three archives and matching SHA-256 checksums before
   creating the GitHub Release.
6. Verify the published archive names, checksums, and executable versions
   manually. Do not describe artifacts as signed or notarized.

## Supported binaries

- `preagent-v0.1.0-Windows-X64.tar.gz`: `preagent.exe`
- `preagent-v0.1.0-Linux-X64.tar.gz`: `preagent`
- `preagent-v0.1.0-macOS-ARM64.tar.gz`: `preagent`

Every archive has a neighboring `.sha256` text file. GitHub Actions
development artifacts are not GitHub Releases. Platform coverage does not
include Windows ARM, Linux ARM or Intel macOS.

## Intentionally deferred

- Automatic matching of tasks to agent/model/effort, which requires
  validated model capabilities and outcome evidence.
- Embedded SLM and model redistribution/license checks.
- Public claims based on v2 candidate tasks before authentic human reviews,
  transitive license audit and frozen fixture controls.
- Paid service integrations, background telemetry, installers, signing or
  automatic configuration changes.

Keep the user-facing status accurate even if these milestones are not reached.
