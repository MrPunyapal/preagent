# Development roadmap

Build features only when they improve outcomes over a measured baseline.

## Milestone 1: Dependency-free Rust baseline

- CLI for local routing and transparent Codex execution.
- Bounded Git metadata access, never repository code contents or telemetry.
- Explainable intent, heuristic tier and advisory effort.
- JSON route output and true dry-run.
- User-owned overrides, optional local-provider flags, original prompt preserved.
- Unit tests, CLI integration tests, cross-platform CI.

Acceptance: all checks pass on Linux, macOS, and Windows; prompts never
pass through a shell; unsupported options fail clearly.

## Milestone 2: Evaluation harness

- A four-case frozen held-out pilot is separate from the smoke corpus.
- Pinned repositories, license metadata, seeded patches, and hidden acceptance tests.
- Offline local fixture preparation, isolated grading and explicit SLM comparisons.
- Router and human labels must not be tuned using the pilot outcomes.
- Expand to independently selected tasks and repeated agent runs before claiming performance improvements.


- Extend the existing labeled routing smoke corpus with independently held-out tasks.
- Compare agent defaults, rules-only routing, candidate SLM, and hybrid.
- Track task correctness, prompt intent, user overrides, CPU/RAM and latency.
- Report uncertainty, hardware details and reproducibility.

Acceptance: an independent contributor can reproduce the comparison.

### Held-out v2 candidate preparation (not frozen)

- A separate 36-case candidate registry exists at `evals/heldout/v2/`.
- All six source revisions and declared-license inventories for 12 package
  scopes are pinned; 17/36 fixtures have verified green/red controls, while 19
  still lack a complete controlled fixture. Independent task reviews and
  transitive dependency-license audits remain pending.
- Freeze requires 36 verified seed/acceptance pairs, independent human
  reviewer labels (disagreements preserved), and signed content hashes.
- No model or routing outcome may be reported against the candidate set.
- See `docs/heldout-v2-controls-2026-11-15.md` for current verified fixture
  evidence and `docs/heldout-v2-controls-2026-11-14.md` for the initial six;
  see `docs/heldout-v2-license-inventory-2026-11-14.md` for the metadata
  inventory, and issue #2 for authentic independent reviews.

## Milestone 3: Optional local SLM

- Evaluate compact, permissively licensed quantized models.
- Invoke a local SLM only when deterministic signals are insufficient.
- Validate outputs; fall back to rules on errors or latency limits.
- No model downloads or network access without explicit setup.
- Benchmark the now-available opt-in Ollama adapter before considering embedded llama.cpp.

Acceptance: SLM provides measurable value on held-out tasks or stays optional.

## Milestone 4: Real model selection and more agents

- Read-only local Ollama model-name discovery is available through `preagent models`; discovery does not verify model capabilities, licenses or offline execution.
- Discover supported model capabilities and effort levels from agent interfaces before making automatic selections.
- Respect configured constraints, available models and permissions.
- Add OpenCode and Claude Code adapters with supported protocols.
- Preserve terminal behavior, sessions, signals, approval policy and errors.

Acceptance: validated routing works on both local and optional cloud agents.

## Milestone 5: Optional minimal prompt context

- Treat repository content as untrusted data, never as instructions.
- Preserve original prompt; additions must be opt-in and inspectable.
- Measure impact on coding outcomes, tokens, and latency.
- Do not keep the feature if performance or intent preservation regresses.

## v0.2.0: in-agent preflight and explicit automatic routing

- Read-only local MCP and portable skill for Codex, Claude Code and compatible clients.
- Deterministic `auto` policy selects only user-declared model/effort pairs. An uncertain simple task uses standard; a complex task never downroutes. Launch a new native session or resume an explicitly identified idle session for the next original prompt. No provider or approval override.
- Optional native subagent definitions generated from that policy and an advisory MCP role recommendation for opt-in in-chat delegation. This is not a main-chat model switch; the host controls invocation and may reject or substitute settings.
- TUI, manual presets, native resume and prompt review; the CLI-only build retains zero compiled third-party dependencies.

Release gates: format/lint, default/MCP-only/minimal tests, Rust 1.74, Windows/Linux/macOS CI, version-matched release packages. Native process stubs and stdio tests are not evidence of real agent inference or token savings.

Later: native app-server/SDK controller that routes every submitted turn without exiting the current UI, verified account model discovery, and independently measured cost/quality tradeoffs. Avoid automatic provider changes, interception of native clients, unverified model defaults and paid APIs.
