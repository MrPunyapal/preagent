# Experimental OpenCode 2.4.1 session routing

This optional server plugin selects a model and native variant for each eligible
primary request in one explicitly named session. It leaves the session's model
selection (the **anchor**) intact. It runs the local Preagent policy preview
with the original text on stdin. It does not rewrite the prompt, set permissions,
change providers, install models or add a dependency to the Rust CLI.

**Use a fresh session.** This experiment requires a caller-supplied ID before
the first prompt. There is no automatic session discovery, live attachment or
MCP switch. An unlisted session or a disabled plugin uses native behavior.
OpenCode can run without a plugin that failed to load. Verify activation before
sending any prompt. Native OpenCode calls may use a metered provider, including
for auxiliary requests. Use only an explicitly approved local provider for a
no-cost trial.

## Prerequisites

- OpenCode **2.4.1**, a trusted Preagent executable with the machine-readable
  policy preview (v0.4.0 or later), and a trusted policy file. For a source
  build, use the plugin from the same revision as the executable. A local
  build can use `cargo build --offline --locked --no-default-features`.
- An already configured provider with three verified chat models and variants.
  The anchor and selected model must be enabled and active, support tools and
  text, and have matching capabilities, limits, compatibility and tool selection
  (patch versus edit/write). Use stable local files in directories writable
  only by you. Hash checks cannot prevent concurrent replacement.
- A private server with a single client, a clean project, and no other routing
  or prompt-modifying plugins. Keep the server and its settings stable throughout.

For repeated primary requests on one prompt, the plugin also checks that the
catalog `modelID` behind each of the anchor and selected references stays
unchanged. A mismatch closes routing for that session. A new prompt after
idle gets a fresh observation. A stable catalog ID cannot verify the actual
provider deployment or detect a change after the check.

## Get the plugin for a release

1. From the [same release](https://github.com/MrPunyapal/preagent/releases),
   get the platform archive, its `.sha256` file and **Source code (zip)**.
   Check the platform archive against its checksum before extracting the CLI.
   The checksum covers the binary archive only.
2. From the ZIP's top-level folder, copy only `integrations/opencode/package.json`
   and `integrations/opencode/session.mjs` into one private directory outside
   plugin discovery paths. Keep the names and bytes intact. No Git checkout,
   Rust build or npm install is needed.
3. Compare the files with the exact release commit before loading them. For
   [v0.4.0](https://github.com/MrPunyapal/preagent/releases/tag/v0.4.0), the
   [tagged source](https://github.com/MrPunyapal/preagent/tree/9bbb6706d91aea9fd1dd4dbeacd197af701a2912/integrations/opencode)
   has these SHA-256 digests:

   | File | SHA-256 |
   | --- | --- |
   | `package.json` | `93863f5fc0bf2bd8046269157470d07e10846a759646ed6eef47009d892cee69` |
   | `session.mjs` | `c889e83ef0fa8f3beeaeb0daeeae67a495f8484f1e85491c5238a331326b5ffc` |

   For releases with **Optional OpenCode plugin** notes, confirm that the
   release tag resolves to the full commit listed there. Use that release's
   two SHA-256 values. The notes are editable. They help verify file integrity but cannot
   independently establish authorship.

   **Before importing the plugin**, run the command for your platform in
   the final directory you'll use for `plugins[0].package`. Match each file
   to its named digest above or in the release notes. Stop on any mismatch.

   | Platform | Command |
   | --- | --- |
   | Windows PowerShell | `Get-FileHash -Algorithm SHA256 -LiteralPath .\package.json, .\session.mjs` |
   | Linux | `sha256sum package.json session.mjs` |
   | macOS | `shasum -a 256 package.json session.mjs` |

   The v0.4.0 adapter lacks the later alias and context rechecks described
   here. Follow the [v0.4.0 guide](https://github.com/MrPunyapal/preagent/blob/v0.4.0/integrations/opencode/README.md)
   for that version.

Set `plugins[0].package` to the absolute path of the directory containing
both files. Use the native path on your system, with JSON escaping as needed.
The path setting alone does not enable routing. The example below supplies
the explicit session options and uses Bash on Linux.

## Manual opt-in

Use Node 24 for JSON and hashing. Replace the example model IDs and variants
with your own verified references. Keep the project and policy separate from
the plugin directory. For example, the policy file contains:

```ini
agent=opencode
simple_model=local/fast#low
standard_model=local/base#medium
complex_model=local/strong#high
```

The plugin accepts the exact three references in its allowlist. It verifies
the binary and policy using absolute paths and lowercase SHA-256 digests at
setup and before each selection. Pin the digests from trusted copies, never
from a file you have not reviewed. Set the paths and compare the hashes with your trusted copies:

```bash
preagent=/absolute/path/to/preagent
policy=/absolute/path/to/routing.preagent
sha256sum "$preagent" "$policy"
```

In a dedicated shell, set this **process-local** configuration. The plugin
path is the absolute directory containing `package.json` and `session.mjs`.
The server receives the options through OpenCode's V2 `plugins` array.
Do not place the directory under a global plugin discovery path.

```bash
set -euo pipefail
plugin=/absolute/path/to/plugin-directory
work=/absolute/path/to/empty-project
sid="ses_$(node -p 'require("node:crypto").randomUUID()')"
export OPENCODE_CONFIG_CONTENT="$(node - "$plugin" "$sid" "$preagent" "$policy" <<'JS'
const [directory, sessionID, executable, policy] = process.argv.slice(2)
const hash = path => require("node:crypto").createHash("sha256")
  .update(require("node:fs").readFileSync(path)).digest("hex")
const allowed = { simple: "local/fast#low", standard: "local/base#medium", complex: "local/strong#high" }
const options = { enabled: true, sessionID, agent: "build", anchor: allowed.standard,
  allowed, executable, executableSHA256: hash(executable), policy, policySHA256: hash(policy) }
console.log(JSON.stringify({ plugins: [{ package: directory, options }] }))
JS
)"
```

### When is the choice made, and how can I override it?

The experimental plugin refuses queued prompts. For an accepted prompt, it
evaluates the pinned policy when OpenCode resolves the model. A change to the
policy bytes since setup causes refusal. Repeated resolutions for the same
prompt must agree on the model and variant. Start a fresh session after a
refusal or policy change.

For a manual choice, use `preagent run --agent opencode --model 'provider/model#variant' "your task"`
with a verified model reference. This starts a new chat. The `auto` command
takes its model from the policy. To change automatic routing, update the
policy and configure a fresh plugin session with the new hash and allowlist.

### Preview the policy

Before starting OpenCode, check the exact configuration in this shell. This
loads the trusted local adapter and runs only the Preagent dry-run executable.
A mismatch in any tier stops the check. The variant controls native effort;
the preview mode describes the local CLI selection only.
Check the OpenCode version separately and verify activation and provider
compatibility using the inventory below.

```bash
node --input-type=module - "$plugin" <<'JS'
import { strict as assert } from "node:assert"
import { pathToFileURL } from "node:url"
import { join } from "node:path"

const [{ package: directory, options }] = JSON.parse(process.env.OPENCODE_CONFIG_CONTENT).plugins
assert.equal(directory, process.argv[2])
const { default: plugin, preview } = await import(pathToFileURL(join(directory, "session.mjs")))
assert.equal(plugin.id, "preagent-session-proof")
assert.equal(options.enabled, true)
assert.equal(options.anchor, options.allowed.standard)
for (const [tier, text] of [
  ["simple", "Fix a README typo"],
  ["standard", "Add profile page"],
  ["complex", "Fix authentication regression"],
]) {
  const result = JSON.parse((await preview(options, text)).toString("utf8"))
  assert.equal(typeof result.uncertain, "boolean")
  if (tier === "simple") assert.equal(result.uncertain, false)
  assert.deepEqual(result, {
    schema: 1, tier, uncertain: result.uncertain, agent: "opencode",
    model: options.allowed[tier], effort: null, mode: "new", launched: false,
  })
}
JS
```

Only after the check passes, start the private server in the same shell.

```bash
export OPENCODE_PASSWORD="$(node -p 'require("node:crypto").randomUUID()')"
cd "$work"
url=http://127.0.0.1:4097
opencode serve --hostname 127.0.0.1 --port 4097 &
server=$!
trap 'kill "$server" 2>/dev/null || true' EXIT
```

Choose an unused loopback port. In the same shell, once the server is ready,
check the location-scoped inventory. On a cold start it may take a few seconds
to populate. Proceed only if the exact local plugin is active, the reported
directory is your project, and the catalog contains the expected models and
variants. Stop on any failure or mismatch.

```bash
location="$(node -p 'encodeURIComponent(process.cwd())')"
opencode api --server "$url" GET "/api/plugin?location[directory]=$location"
opencode api --server "$url" GET "/api/model?location[directory]=$location"
```

Look for `id: "preagent-session-proof"`, `source.type: "local"`,
`source.path` equal to the plugin directory and `state.status: "active"`.
Create a named session so automatic title generation is unnecessary.
The anchor here must match the configured reference exactly.

```bash
body="$(node - "$sid" <<'JS'
console.log(JSON.stringify({ id: process.argv[2], title: "Preagent routing trial",
  location: { directory: process.cwd() }, agent: "build",
  model: { providerID: "local", id: "base", variant: "medium" },
  permissions: [{ action: "*", resource: "*", effect: "deny" }] }))
JS
)"
opencode api --server "$url" POST /api/session --data "$body"
```

Confirm the returned ID, agent, anchor and location. The following **optional**
commands send synthetic text to the selected provider. Run them only with an
approved local provider. Wait for a successful idle result before sending the
second prompt. Use the session context to inspect the stored user text and
assistant model references. Native context output contains the session text.

```bash
send_trial() {
  opencode api --server "$url" POST "/api/session/$sid/prompt" --data "$1"
  opencode api --server "$url" POST "/api/experimental/session/$sid/wait"
  opencode api --server "$url" GET "/api/session/$sid"
  opencode api --server "$url" GET "/api/session/$sid/context"
}
send_trial '{"text":"Fix a README typo","delivery":"steer","resume":true}'
# Inspect outcome and model before continuing.
send_trial '{"text":"Fix authentication regression","delivery":"steer","resume":true}'
```

Exit the dedicated shell to stop the private server. To opt out, omit the
plugin configuration on the next launch. Do not reuse an in-flight session
or automatically retry a rejected turn.

## What was verified

The [original Linux proof](https://github.com/MrPunyapal/preagent/actions/runs/51734333914/job/159930357242)
at [b7e60e9](https://github.com/MrPunyapal/preagent/commit/b7e60e973c7cdd898c35ca5d834bc17ab0ca2839)
tested an earlier adapter. The [repeat proof](https://github.com/MrPunyapal/preagent/actions/runs/52522967445/job/162496791730)
at [9661b57](https://github.com/MrPunyapal/preagent/commit/9661b577a0a77ac13796197b074c9ccade75a29f)
used the adapter and Linux CLI built from [3a40714](https://github.com/MrPunyapal/preagent/commit/3a40714f0cf3a43e0aea9bccce40fe43fdba57c8).
The [v0.4.0 release](https://github.com/MrPunyapal/preagent/releases/tag/v0.4.0)
predates that revision and has a different adapter. The repeat proof applies
only to the tested build.

Both trials used a private OpenCode 2.4.1 server, a test-only refusal recorder
and a dummy loopback provider. Two sequential, single-step requests in one
session reached the dummy provider as `fast#low` and `strong#high`, including
variant headers and reasoning fields. The original text and anchor were
preserved. Changed policy, unavailable variant, queued input and stale input
after reload each produced zero provider requests.

The repeat run passed 24 Node tests with one optional CLI test skipped.
Manual selection changes were tested only in mocks. Neither trial used a
real provider or model inference. These results establish no quality or
savings claims and do not cover the Bash recipe, interactive TUI or
multi-step tool loops.

Only plain text
with one pending message is supported. The plugin checks the delivered message
ID and instance marker again before dispatch. It refuses missing or changed
context, concurrent admission, attachments, child or forked sessions, and
incompatible selections. A refusal disables routing for that plugin instance.
Auxiliary requests retain native handling. Expect experimental hooks to change
between versions. Start a fresh test session after a refusal or reload.

See [local plugin resolution](https://github.com/anomalyco/opencode/blob/v2.4.1/packages/core/src/config/plugin/source.ts),
[plugin exports](https://github.com/anomalyco/opencode/blob/v2.4.1/packages/plugin/src/host.ts),
[session API](https://github.com/anomalyco/opencode/blob/v2.4.1/packages/client/src/promise/generated/client.ts)
and [model resolution](https://github.com/anomalyco/opencode/blob/v2.4.1/packages/core/src/session/runner/model.ts).

## Offline checks

From the repository root, run `node --test integrations/opencode/session.test.mjs`.
Set `PREAGENT_PROOF_EXE` to a trusted absolute path to include the optional
Preagent dry-run check. The other tests use in-memory host and subprocess mocks.
