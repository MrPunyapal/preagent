# Routing across catalog changes

**Research proposal for adapter review.** Keep the existing dry-run JSON
and user policy. No new runtime, provider discovery or automatic fallback.
A successful local selection establishes intent only.

## Why validate a pair?

[Preagent's Codex parser](https://github.com/MrPunyapal/preagent/blob/6928d205c189c5749bd41cd609341e0fc09366c9/src/cli.rs#L590-L604)
accepts eight effort names. For each upstream bundled catalog, take only
`models[]` with `visibility == "list"`. Count distinct
`(slug, supported_reasoning_levels[].effort)` pairs and intersect them
with the product of those slugs and the eight parser names.

| Codex source | Listed models | Listed pairs | Intersection | Parser only | Catalog only |
| --- | ---: | ---: | ---: | ---: | ---: |
| [0.160.0](https://github.com/openai/codex/blob/a956835d020762cb2b570053af06f643a11c0ecc/codex-rs/models-manager/models.json) | 8 | 44 | 44 | 20 | 0 |
| [0.180.0](https://github.com/openai/codex/blob/cc8ab2ea5654c15673ca3095fee461c88429a0c3/codex-rs/models-manager/models.json) | 12 | 69 | 68 | 28 | 1 |

For example, 0.180.0 lists `persistent` for `gpt-6.3-astra` and omits
`ultra` for `gpt-6-luna`. Neither a syntax check nor this offline count
establishes availability for a particular caller. Do not widen the parser
or infer equivalence from these examples.

## Proposed adapter evidence v1

Bind a decision to the exact adapter and host builds, operation, schema
version, policy digest, approved provider and session anchor. Use a fresh
per-request catalog and bind the selected native tuple and relevant capability
values to that request in memory. Invalidate on any relevant change. Never
persist prompts, credentials or session identifiers in calibration records.

- **OpenCode** uses provider, model and native variant. Require a unique active
  anchor and target, unambiguous variant, matching input, output, tools,
  limits, compatibility and tool selection. The [resolver](https://github.com/anomalyco/opencode/blob/e78283a2217c8c7501c5b45a4687ab1781f8e8c2/packages/core/src/session/runner/model.ts#L127-L145)
  keeps the provider. The experimental plugin targets 2.4.1. A similar
  hook in 2.6.7 does not qualify that version.
- **Codex App Server** would require a complete provider-specific
  [model list](https://github.com/openai/codex/blob/cc8ab2ea5654c15673ca3095fee461c88429a0c3/codex-rs/app-server-protocol/schema/json/v2/ModelListResponse.json)
  with one exact visible model and advertised effort accepted by the policy
  parser. Use only an owned idle thread. [Both overrides persist](https://github.com/openai/codex/blob/cc8ab2ea5654c15673ca3095fee461c88429a0c3/codex-rs/app-server-protocol/schema/json/v2/TurnStartParams.json#L873-L894).
  Revalidate both every turn. No claim of control over a native client.

Outside opt-in, leave the host alone. Preserve explicit choices. Inside a
bound request, refuse on conflict, stale delivery, ambiguous identity,
missing capabilities, unknown contract version, incomplete catalog or
unsupported pair. No provider change, closest-effort substitution, default
retry or replay. Offer manual review. An uncertain simple route stays at
least standard. A refusal by a plugin cannot guarantee host-wide blocking
if the plugin never loaded.

## Falsification and calibration

The [offline plugin tests](../integrations/opencode/session.test.mjs)
exercise repeated resolution with a simulated host. Reordering or retiring
an unrelated model should preserve the pair. Removing, duplicating or
moving the target, losing the variant, disabling the anchor or changing
its limit must refuse and stay closed. These checks cover only part of
the proposal. They do not observe a provider request.

For a future separately approved study, freeze independently reviewed
tasks by repository and risk class before evaluating. Require clean-pass
and seeded-fail controls for each task. Compare the routed pair with a
fixed approved anchor under identical inputs, tools, permissions and
budgets. Include same-model effort changes and same-effort model changes
where supported. Randomize order in clean copies. Keep refusals, retries
and timeouts in the denominator and separate infrastructure failures.
Report paired pass/fail counts, regressions, abstention rate, actual
observed selections, latency and usage by class. Never impute cost from
a tier. Reject any unauthorized selection or new critical regression.
Require a predeclared quality margin and paired uncertainty bounds before
claiming savings. Requalify changed tuples. The [v2 candidates](../evals/heldout/v2/candidates.json)
remain unfrozen and provide no model-quality results.
