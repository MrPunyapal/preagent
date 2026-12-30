# Changelog

Preagent follows semantic versioning for its command-line interface, with
experimental features explicitly identified.

## 0.4.1

- Keep deadlock and race-condition repairs in the complex tier when the
  request also includes a small documentation edit.
- Reject embedded NUL bytes in agent prompts before preview or launch and
  reject control characters in explicit model names. Text-only routing
  still accepts NUL. Limit scoped resume help to native session options.
- Reject unsupported explicit MCP discovery versions and allow a supported
  retry. Bare discovery still works without initializing a session.
- The opt-in OpenCode 2.4.1 plugin now refuses catalog model ID changes
  across repeated resolutions of one prompt. It rechecks the user's session
  selection after context reads and at the context hook.
- Document how to verify the two plugin files from the matching source ZIP.
  Release notes include the full commit and each file's SHA-256 digest.
  The plugin remains separate from the CLI archives.

The [isolated Linux trial](https://github.com/MrPunyapal/preagent/actions/runs/52522967445/job/162496791730)
used the same adapter with the CLI built from [3a40714](https://github.com/MrPunyapal/preagent/commit/3a40714f0cf3a43e0aea9bccce40fe43fdba57c8).
Two turns in one fresh session reached a dummy loopback provider with
different models and reasoning variants. Changed policy, an unavailable
variant, queued input and stale input after reload each sent zero requests.
Manual selection changes were tested in mocks only. The trial establishes
no production provider compatibility, inference quality or savings.
Codex and Claude Code retain explicit CLI handoff for new or idle sessions.
Automatic switching inside their running chats remains unverified.

## 0.4.0

- Extend opt-in automatic policy selection to new OpenCode sessions using
  explicitly configured model IDs from one provider and native variants.
  Keep automatic provider switching and unsupported resume/delegation disabled.
- Add a machine-readable dry-run policy preview for integrations. It reports
  the selected model and variant without launching an agent or rewriting prompts.
- Improve routing when a low-cost documentation edit is mixed with a debugging
  or regression request; retain the higher-risk task's routing.
- Include an experimental, manually enabled OpenCode 2.4.1 server integration
  in the repository source. A loopback-provider trial verified two different
  model/variant pairs in one explicitly named fresh session. The optional
  plugin is not bundled in the CLI archives and does not establish commercial
  provider compatibility, coding quality or token savings.
- Document the Codex App Server next-turn protocol and remaining proof limits.
  Real Codex in-session switching and transparent native UI interception have
  not been verified.

## 0.3.0

- The terminal workspace now separates the task editor, local routing advice,
  prompt review and launch preview. The header shows the selected agent and actual
  effort setting. Enter analyzes locally, F5 reviews arguments and F6 confirms launch.
- The editor grows with the task and handles combining marks and joined emoji
  as single graphemes. Long previews support paging. Set `NO_COLOR=1` for
  terminal-default colors.
- Updated the installation guide and clarified the distinction between local
  advice and opt-in model selection via `preagent auto --policy FILE`.

## [0.2.0](https://github.com/MrPunyapal/preagent/releases/tag/v0.2.0)

- Local read-only MCP tool for coding-agent sessions, with risk-aware effort and optional budget preference. Supports modern discovery and legacy stdio initialization; no model calls, file reads or subprocess execution by the MCP tool.
- Portable agent skill and integration documentation.
- Default-feature terminal workspace with explicit confirmation, prompt editing and previews; dependency-free CLI-only and MCP-only variants remain available.
- Native Codex and Claude session picker, current-project continuation and specific session resume; dry-run supported.
- Explicit file-based presets and deterministic prompt-review advice.
- Opt-in automatic tier-to-model/effort policy for Codex and Claude: launch a new native chat or resume a named existing idle session with the original prompt and chosen model. Uncertain simple tasks are raised to standard. No guessed models, automatic provider switches or paid API calls by Preagent.
- Export three native subagent definitions from the same policy; MCP suggests the corresponding configured role for optional in-chat delegation. The host controls subagent execution and may use its own paid services.
- Investigation guidance for uncertain tasks, as well as prior release workflow and installation fixes.

## [0.1.0](https://github.com/MrPunyapal/preagent/releases/tag/v0.1.0) (2026-11-28 UTC)

### Included

- Bounded optional Ollama inference with an explicit `--slm-timeout` override,
  consistent loopback port validation, clearer failure diagnostics and
  deterministic rules-only fallback.
- Rust CLI with deterministic, explainable simple/standard/complex task tiers.
- Optional local Ollama classification and local registered-model discovery;
  both are opt-in and never download a model.
- Native Codex, Claude Code and OpenCode launch commands with explicit
  agent/model/effort overrides and unchanged prompt forwarding.
- Explicit Codex `--effort none` for models that do not support reasoning;
  no effort override is applied by default.
- Exact prompt input from a positional argument, bounded UTF-8 stdin or a
  local UTF-8 prompt file. File input leaves interactive stdin available.
- `doctor`, JSON output for machine-readable inspection, and a routing
  regression smoke corpus.
- Safe `quickstart`, command-specific `help`/`--help`, verbose diagnostics,
  Windows shim-only guidance, and actionable launch errors.
- Platform-specific CI artifact installation, checksum verification and
  troubleshooting instructions without an installer or model downloads.
- Separate pinned regression-control tooling for coding-task evaluations.
  The v2 candidate dataset is not frozen and has no model-performance scores.
- Windows x64, Linux x64 and macOS ARM64 CI binary archives and SHA-256
  checksums, with version and completeness gates before publication.

### Deliberately not included

- Automatic model choice, automatic effort overrides, or hidden prompt changes.
- A bundled small language model, model downloads, or hosted inference.
- Verified agent performance improvements or a frozen v2 benchmark.
- Code signing, notarization, a package-manager installation, or support for
  platforms outside the three currently tested binary targets.

Read [release readiness](docs/release-readiness.md) for known compatibility
limits, publication provenance and remaining verification checks.
