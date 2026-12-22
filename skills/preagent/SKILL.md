---
name: preagent
description: Review a coding task's scope, risk, reasoning effort and verification before expensive or high-risk work. Use when the user explicitly asks for Preagent, task routing, conserving coding-agent usage or preflight prompt review.
---

# Preagent task preflight

Call the configured Preagent MCP server's `review_task` tool with the original
user task and, if the user expressed a preference, budget equal to conserve,
balanced, or quality. Do not include unrelated repository contents, credentials,
or private information not needed for task review.

Use the returned reasons and suggestions to identify missing details and a
suitable effort level. The output is advisory; never downgrade high-risk work
solely to conserve usage. The tool does not know subscription balances or costs.
Do not automatically change the main chat's model, provider, effort or permissions, rewrite
the user task, or start another agent. An already-running turn cannot be rerouted.
If the user asks for a different model or effort, explain how to choose it in the
native client for subsequent turns.

If the user explicitly opts into native subagent routing, use the returned `suggested_delegate` role (preagent-simple, preagent-standard or preagent-complex) only when that exact native custom agent is installed and its model/effort configured by the user. Delegate a single bounded task, use the native host's permission and provider settings, and wait for its result. Do not spawn additional agents, duplicate work, override the profile or silently fall back. Report when the role is unavailable or when the host substitutes a model. This delegates work; it does not change the main chat's model.

If MCP is unavailable, report that and use the documented CLI only if the user
wants it. Do not auto-install a server, run a model, download anything or alter
configuration. For preflight only, return the recommendation before proceeding
unless the user requested that you carry on.
