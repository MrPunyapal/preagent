# Use Preagent inside a coding agent

Preagent v0.2.0 provides a local, read-only stdio MCP tool called `review_task`.
It accepts the task and an optional budget preference (conserve, balanced, quality),
then returns the deterministic intent, risk tier, suggested effort, reasons, and
prompt-review suggestions. It never starts an agent, calls a model, reads your
repository, stores the prompt, or changes the provider, model, effort, or permissions.
The agent itself may use subscribed or metered inference; the MCP tool has no
ability to inspect actual credit balances or prices.

Use the v0.2.0 executable from a verified release, or a locally built candidate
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
missing details. Do not silently switch models. An already-running model cannot
be changed for the turn that invoked the tool. The user can change the model or
effort in the native agent for subsequent turns.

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
