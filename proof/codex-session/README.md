# Preagent and Codex App Server isolation trial

This is a disposable client-owned stdio experiment. It creates one new ephemeral
thread. It cannot intercept a Codex TUI, change an existing conversation, or use
MCP to control a client. No real inference is part of the trial.

## Offline tests

Run `node --test trial.test.mjs` with Node 24. These tests inject all RPC messages,
policy outcomes and HTTP bodies in memory. No listener, binary or provider starts.

## Inputs for a separately approved trial

Use a disposable x86_64 Ubuntu guest with no host mounts, no network uplink, no
credentials, no other sessions, and a fresh unprivileged user. Use a clean local
directory outside all checkouts, with no ancestor configuration. Review the patch
and verify the harness hashes before staging. No fetch, package install or workflow
dispatch is part of these scripts. Stop if either exact artifact is unavailable.

- Stage `codex.tar.gz` from the official [rust-v0.180.0 asset](https://github.com/openai/codex/releases/download/rust-v0.180.0/codex-x86_64-unknown-linux-musl.tar.gz).
  Release asset ID 925098112, 127284127 bytes, SHA-256
  `5e71d014a798f154f0bf569f7b3b580b6506ddc3981fadbe8c7947c9bb8ea008`.
  The tag resolves to `cc8ab2ea5654c15673ca3095fee461c88429a0c3`.
  Expect exactly one member named `codex-x86_64-unknown-linux-musl`.
- Stage the executable `preagent` with mode 0700 from
  [run 51619916032](https://github.com/MrPunyapal/preagent/actions/runs/51619916032),
  head `4e3e077a756d5e8f74b44456f5c78e6ad8d8d8a1`.
  Artifact `preagent-Linux-X64` ID 17782121915, archive SHA-256
  `05a7225d9ebbcdac23415c0126733de1484b8bc2d4e3a3633f0cd74ff2bd6345`.
  Use only `target/release/preagent`, SHA-256
  `ba7d6f6dc2902aaac980b365b7bd9eaee6f7baa2a0dc3568d214c40343ba3bbb`.
  The originating run failed overall. The [successful OpenCode proof](https://github.com/MrPunyapal/preagent/actions/runs/51734333914/job/159930357242)
  independently checked that executable digest. Do not substitute a later build.
- Stage just `trial.mjs` and `run.sh` beside these two files. Use trusted system
  Node 24, Bash, GNU tar, iproute2, util-linux and noninteractive sudo for fresh
  namespace setup. Stop if the guest disallows unshare or capability dropping.

After separate owner approval, in the disposable directory only, run

```bash
PREAGENT_PROOF_APPROVED=offline-netns timeout --kill-after=10s 180s bash run.sh
```

The shell verifies both pins, creates new network and PID namespaces, raises only
loopback, probes IPv4 and IPv6 routes, then drops groups, capabilities and root
privileges. The Node process must be PID 1. It rechecks the namespace, interface
and route tables, capabilities, no-new-privileges and both byte pins before
extracting the verified archive. It creates a fresh home and policy. The only
network endpoint is a private loopback HTTP server. The children get a fixed
environment with no tokens, proxy settings or inherited account state. Destroy
the guest after the attempt. Never rerun in a populated lab directory.

## Acceptance and limitations

The client checks the configured provider, model catalog, read-only sandbox and
idle thread. It uses Preagent's dry-run JSON selection for each exact stdin
prompt. The two starts must match one thread and distinct turn IDs. Each turn
requires its acknowledgement, started and completed events, and active-to-idle
transition. Unmatched responses, approvals, tools, unknown events and ambiguous
state stop the trial. No steering or retry. The provider checks exactly two
ordered requests, full user text history, authentication-free headers, and
`model` plus `reasoning.effort` on the wire. It replies with text-only SSE.
Success requires a clean host exit. Do not print raw messages or error bodies.

The model names are local fixture labels. This checks transport only. A changed
archive layout, unsupported catalog, additional native notification, extra
request or shutdown mismatch can stop the proof. Investigate against the pinned
contract before changing a gate. Mock success alone says nothing about native
startup, tool execution, routing quality or user-facing integration.

[Turn schema](https://github.com/openai/codex/blob/cc8ab2ea5654c15673ca3095fee461c88429a0c3/codex-rs/app-server-protocol/schema/json/v2/TurnStartParams.json)
[Lifecycle test](https://github.com/openai/codex/blob/cc8ab2ea5654c15673ca3095fee461c88429a0c3/codex-rs/app-server/tests/suite/v2/thread_status.rs#L65-L123)
[Mock config](https://github.com/openai/codex/blob/cc8ab2ea5654c15673ca3095fee461c88429a0c3/codex-rs/app-server/tests/common/config.rs#L134-L151)
[SSE fixture](https://github.com/openai/codex/blob/cc8ab2ea5654c15673ca3095fee461c88429a0c3/codex-rs/core/tests/common/responses.rs#L865-L945)
