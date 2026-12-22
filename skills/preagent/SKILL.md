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
Do not automatically change the model, provider, effort or permissions, rewrite
the user task, or start another agent. An already-running turn cannot be rerouted.
If the user asks for a different model or effort, explain how to choose it in the
native client for subsequent turns.

If MCP is unavailable, report that and use the documented CLI only if the user
wants it. Do not auto-install a server, run a model, download anything or alter
configuration. For preflight only, return the recommendation before proceeding
unless the user requested that you carry on.
