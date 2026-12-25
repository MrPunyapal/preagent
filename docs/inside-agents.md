# Use Preagent inside a coding agent

Preagent provides a local, read-only stdio MCP tool called `review_task`.
It accepts the task and an optional budget preference (conserve, balanced, quality),
then returns the deterministic intent, risk tier, suggested effort, reasons, suggested native delegate role, and
prompt-review suggestions. It never starts an agent, calls a model, reads your
repository, stores the prompt, or changes the provider, model, effort, or permissions.
The agent itself may use subscribed or metered inference; the MCP tool has no
ability to inspect actual credit balances or prices.

Use a default-feature executable (v0.2.0 or later) from a verified release, or a locally built candidate
(`cargo build --locked --release`). Point the client to the absolute verified
binary path if Preagent is not on PATH. Do not configure untrusted binaries.

## Codex

```sh
codex mcp add preagent -- preagent mcp
codex mcp list
```

In the Codex app, add a local STDIO MCP server named preagent, with executable
Preagent and argument `mcp`, using Settings > MCP servers. Restart the session if
required by the client. See [Codex MCP setup](https://learn.chatgpt.com/docs/extend/mcp?surface=cli).

## Claude Code

```sh
claude mcp add --transport stdio preagent -- preagent mcp
claude mcp list
```

Use the scope appropriate to your project; see [Claude Code MCP](https://code.claude.com/docs/en/mcp).
Windows users should specify the full native `preagent.exe` path where necessary.

## OpenCode

Add the following to the existing OpenCode configuration, merging the `mcp`
object without replacing other settings:

```json
{
  "mcp": {
    "preagent": {
      "type": "local",
      "command": ["preagent", "mcp"],
      "enabled": true
    }
  }
}
```

See [OpenCode MCP configuration](https://opencode.ai/docs/mcp-servers/).

## Example in the existing chat

> Use Preagent to review this task before coding. I'm conserving usage: fix the
> failing login test without changing the authentication contract.

The assistant calls `review_task` with the task and budget. Treat the response
as advice: if it is high-risk or uncertain, keep sufficient effort and ask for
missing details. Do not silently switch models. An already-running model cannot be changed by this MCP tool. Use the separate explicit auto-routing command below to switch the model for the next native turn, or opt into a single configured subagent in the current chat.

The server supports a minimal tool-only subset of MCP 2026-07-28 discovery and
legacy 2025-11-25/2025-06-18/2025-03-26/2024-11-05 initialization over newline-delimited
stdio. The local process tests validate this subset, but actual client versions may
differ; independently verify each installed client before claiming compatibility.

Optional portable `skills/preagent/SKILL.md` guides agents on when and how to use the
tool. Copy the complete skill directory to `$HOME/.agents/skills/preagent` for
[Codex](https://learn.chatgpt.com/docs/build-skills) (`$preagent`), or
`$HOME/.claude/skills/preagent` for [Claude Code](https://code.claude.com/docs/en/skills)
(`/preagent`). For project-local use, copy into the corresponding `.agents/skills`
or `.claude/skills` directory in the project. Review the skill and do not overwrite
an existing skill of the same name. Installation is manual; Preagent does not modify
the user's agent configuration.
The minimal `--no-default-features` build omits MCP and TUI while retaining the CLI.

## Actual automatic switching: next native turn

Create a policy file with only model IDs and effort levels you have verified are
available under your selected native provider. All three tiers are required.

```ini
agent=codex
simple_model=YOUR_SMALL_MODEL
simple_effort=low
standard_model=YOUR_EVERYDAY_MODEL
standard_effort=medium
complex_model=YOUR_STRONG_MODEL
complex_effort=high
```

For Claude Code use `agent=claude` and its supported model IDs and efforts. The following session-resume and delegation examples are for Codex and Claude.
Preagent chooses the tier from the original prompt and optionally Git metadata;
uncertain simple tasks are raised to standard. The deterministic risk tier is
not an empirical model-capability or cost estimate. Do not route a risk tier
to a model you have not verified for that kind of task.

```sh
preagent auto --policy routing.preagent --dry-run "Fix README typo"
preagent auto --policy routing.preagent --session SESSION_ID --dry-run "Fix authentication"
preagent auto --policy routing.preagent --session SESSION_ID "Fix authentication"
```

The last command resumes the specified **idle** native session with the selected
model and effort, and passes the original prompt as one argument. Without
`--session` it launches a new native chat. The existing active client should
be idle/closed before you resume. This is a next-turn handoff through native
CLI commands, not an interception of prompts within a running native UI. A
later prompt typed directly inside that agent will use its native settings.
Preagent does not set provider, approval mode, sandbox mode, or billing
configuration. It cannot detect cache costs, actual balance or account model
availability; validate the policy with the native agent first. A failed launch
does not silently retry with another model. Codex [resume reference](https://learn.chatgpt.com/docs/developer-commands?surface=cli)
and Claude [CLI reference](https://code.claude.com/docs/en/cli-reference).

For OpenCode V2, use explicit model references from the same provider in all
three tiers. These are placeholders; replace them with models and optional
variants from your own available catalog:

```ini
agent=opencode
simple_model=YOUR_PROVIDER/YOUR_SMALL_MODEL
standard_model=YOUR_PROVIDER/YOUR_EVERYDAY_MODEL
complex_model=YOUR_PROVIDER/YOUR_STRONG_MODEL#YOUR_VARIANT
```

Run `preagent auto --policy routing.preagent --dry-run "Fix README typo"`
to preview a new OpenCode mini session. No separate effort keys are accepted.
Preagent passes one exact model reference to `opencode mini --model`; the
native agent resolves the model/variant and controls availability and charges.
No cross-provider fallback is added by Preagent. OpenCode resume and
delegate export are intentionally unsupported for this policy; this is
not automatic switching inside an already-running chat. See the
[OpenCode models reference](https://opencode.ai/docs/models/#variants).

On Windows, the npm installation of OpenCode V2 may put only `.cmd` and
PowerShell shims on `PATH`. Preagent deliberately launches native `.exe`
files instead. If you installed `@opencode/cli` through npm, verify and add
its actual binary directory for the current PowerShell session only:

```powershell
$native = Join-Path (npm.cmd root -g) '@opencode\cli\bin'
if (-not (Test-Path (Join-Path $native 'opencode.exe') -PathType Leaf)) { throw 'Native OpenCode executable not found' }
$env:Path = "$native;$env:Path"
preagent doctor
```

Use your own verified native binary location if you installed it elsewhere.
This does not change global `PATH` or OpenCode configuration.

### Machine-readable preview for local integrations

```sh
preagent auto --policy routing.preagent --dry-run --json --no-git --stdin
```

Supply the original prompt on standard input and close it. The JSON result
has schema version `1`, the effective tier, uncertainty flag, agent, selected
model, optional effort (null for OpenCode), mode (`new` or `resume`), and
`launched: false`. It omits the prompt, session ID, repository metadata and
native arguments. Invalid policies or options return nonzero status and no
JSON result. `--json` requires `--dry-run`. This interface selects a policy
locally; an integration must separately implement its host's explicit
model-selection mechanism and respect the user's provider and permissions.
Use the existing text dry run to inspect the exact native command.

For a separate, explicitly enabled experiment with per-request routing in
one fresh OpenCode 2.4.1 session, see the [local server plugin](../integrations/opencode/README.md).
It requires the machine-readable preview above. The MCP tool remains advisory.

## Optional delegation inside an existing chat

Generate three matching Codex or Claude subagent definitions without touching installed settings:

```sh
preagent delegates --policy routing.preagent
preagent delegates --policy routing.preagent --output preagent-agents
```

The second form creates a new directory and writes three files; it never overwrites
a directory that already exists. Review them and copy the files to the native
agent directory in your project, without replacing existing agent definitions:
`.codex/agents/` for Codex or `.claude/agents/` for Claude Code. Install the
portable Preagent skill described above. To opt in, ask in the existing chat:

> Use Preagent to route this task to one configured model-specific subagent.

The MCP report returns one suggested role, `preagent-simple`,
`preagent-standard`, or `preagent-complex`. The skill directs the native host
to use that configured role only when the user opted in. The main chat model
does not change. The host retains permissions and may reject or substitute
models; verify the actual agent and avoid repeated/nested calls. Delegation can
consume more tokens than a single routed turn. See [Codex custom agents](https://learn.chatgpt.com/docs/agent-configuration/subagents)
and [Claude Code custom subagents](https://code.claude.com/docs/en/sub-agents).

Local tests verify exact CLI arguments, effort/model selection, resume behavior
with isolated native stubs, exported definitions, and stdio tool results.
Real model quality, usage savings and automatic host delegation have not been
measured. No paid inference is part of these tests.
