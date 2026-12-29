import test from "node:test"
import assert from "node:assert/strict"
import { EventEmitter } from "node:events"
import { PassThrough } from "node:stream"
import { createHash } from "node:crypto"
import { readFile, writeFile, mkdtemp, unlink, rmdir } from "node:fs/promises"
import { tmpdir } from "node:os"
import { resolve } from "node:path"
import plugin, { setup, preview } from "./session.mjs"

const key = "preagent.route.v1"
const sessionID = "ses_proof"
const anchor = { providerID: "dummy", id: "base", variant: "medium" }
const allowed = { simple: "dummy/fast#low", standard: "dummy/base#medium", complex: "dummy/strong#high" }
const policy = "agent=opencode\n" + Object.entries(allowed).map(([tier, model]) => tier + "_model=" + model + "\n").join("")
const sha = value => createHash("sha256").update(value).digest("hex")
const reply = (fields = {}) => Buffer.from(JSON.stringify({
  schema: 1, tier: "simple", uncertain: false, agent: "opencode", model: allowed.simple,
  effort: null, mode: "new", launched: false, ...fields,
}))
const event = () => ({ sessionID, model: { ...anchor }, agent: "build", kind: "primary" })
const admission = (text = "Fix a README typo", messageID = "msg_one") =>
  ({ sessionID, messageID, delivery: "steer", prompt: { text }, metadata: { other: true } })

async function fixture(run, overrides = {}) {
  const hooks = new Map()
  const messages = []
  const session = { id: sessionID, agent: "build", model: { ...anchor }, time: {} }
  const data = ["fast", "base", "strong"].map(id => ({
    id, modelID: id, providerID: "dummy", enabled: true, status: "active",
    capabilities: { tools: true, input: ["text"], output: ["text"] },
    variants: ["low", "medium", "high"].map(id => ({ id })), limit: { context: 8192, output: 1024 },
  }))
  const file = resolve("Cargo.toml")
  const digest = sha(await readFile(file))
  const host = {
    options: { enabled: true, sessionID, agent: "build", anchor: allowed.standard, allowed,
      executable: file, policy: file, executableSHA256: digest, policySHA256: digest, ...overrides },
    session: {
      hook: async (name, fn) => { hooks.set(name, fn); return { dispose: () => hooks.delete(name) } },
      get: async () => session,
      context: async () => messages,
    },
    model: { list: async () => ({ data }) },
  }
  const dispose = await setup(host, run)
  const deliver = async input => {
    await hooks.get("prompt")(input)
    messages.push(structuredClone({ type: "user", id: input.messageID, ...input.prompt, metadata: input.metadata }))
  }
  const select = input => hooks.get("experimental.model.resolve")(input)
  return { hooks, messages, session, host, data, dispose, deliver, select }
}

test("the local package exports an opt-in server plugin", async () => {
  const manifest = JSON.parse(await readFile(new URL("./package.json", import.meta.url)))
  assert.equal(manifest.private, true)
  assert.equal(manifest.type, "module")
  const entry = await import(new URL(manifest.exports["."], import.meta.url))
  assert.equal(entry.default, plugin)
  assert.equal(plugin.id, "preagent-session-proof")
  assert.equal(await plugin.setup({ options: {} }), undefined)
  const f = await fixture(() => assert.fail("unexpected selector"))
  await f.dispose()
  const dispose = await plugin.setup(f.host)
  assert.equal(f.hooks.size, 4)
  await dispose()
  assert.equal(f.hooks.size, 0)
})

test("two delivered prompts route separately and retain the original session selection", async () => {
  const seen = []
  const f = await fixture(async (_, prompt) => {
    seen.push(prompt)
    return seen.length === 1 ? reply() : reply({ tier: "complex", model: allowed.complex })
  })
  const prompts = ["  Fix a README typo\r\n", "Fix authentication regression\n保留 \"quotes\" & $x"]
  for (const [i, text] of prompts.entries()) {
    const input = admission(text, "msg_" + i)
    await f.deliver(input)
    assert.deepEqual(input.prompt, { text })
    assert.equal(input.metadata.other, true)
    assert.equal(JSON.stringify(input.metadata).includes(text), false)
    const request = event()
    await f.select(request)
    assert.deepEqual(request.model, { providerID: "dummy", id: i ? "strong" : "fast", variant: i ? "high" : "low" })
    assert.deepEqual(Object.keys(input.metadata[key]).sort(), ["messageID", "nonce", "sessionID"])
    await f.hooks.get("context")({ ...request, messages: [{
      role: "user", id: input.messageID, metadata: input.metadata, content: [{ type: "text", text }],
    }] })
    await f.hooks.get("experimental.idle")({ sessionID, background: [] })
    assert.deepEqual(f.session.model, anchor)
  }
  assert.deepEqual(seen, prompts)
  await f.dispose()
  assert.equal(f.hooks.size, 0)
})

test("one prompt refuses a remapped catalog model behind either stable reference", async () => {
  for (const index of [0, 1]) {
    const f = await fixture(() => reply())
    try {
      f.data[0].modelID = "fast-deployment-v1"
      f.data[1].modelID = "base-deployment-v1"
      await f.deliver(admission())
      const first = event()
      await f.select(first)
      assert.deepEqual(first.model, { providerID: "dummy", id: "fast", variant: "low" })

      f.data[2].modelID = "unrelated-v2"
      const repeat = event()
      await f.select(repeat)
      assert.deepEqual(repeat.model, first.model)

      // Same id, provider, variant, capabilities, limits and edit-tool family.
      const previous = f.data[index].modelID
      f.data[index].modelID = previous.replace("-v1", "-v2")
      const changed = event()
      await assert.rejects(f.select(changed), /refused/)
      assert.deepEqual(changed.model, anchor)
      assert.deepEqual(f.session.model, anchor)
      f.data[index].modelID = previous
      await assert.rejects(f.select(event()), /refused/)
    } finally {
      await f.dispose()
    }
  }
})

test("a new admitted prompt after idle gets its own catalog observations", async () => {
  const f = await fixture(() => reply())
  try {
    await f.deliver(admission())
    await f.select(event())
    await f.hooks.get("experimental.idle")({ sessionID, background: [] })
    f.data[0].modelID = "fast-deployment-v2"
    await f.deliver(admission("Fix a second README typo", "msg_two"))
    const next = event()
    await f.select(next)
    assert.deepEqual(next.model, { providerID: "dummy", id: "fast", variant: "low" })
    assert.deepEqual(f.session.model, anchor)
  } finally {
    await f.dispose()
  }
})

test("disabled, other sessions and auxiliary requests never run the selector", async () => {
  const run = () => assert.fail("unexpected selector")
  assert.equal((await fixture(run, { enabled: false })).hooks.size, 0)
  const f = await fixture(run)
  for (const change of [{ sessionID: "ses_child" }, { kind: "title" }, { kind: "compaction" }, { kind: "generate" }]) {
    const request = { ...event(), ...change }
    await f.select(request)
    assert.deepEqual(request.model, anchor)
  }
  await assert.rejects(f.select(event()), /refused/)
})

test("admission denies queued, concurrent, busy, child, attachments and unbound sessions", async () => {
  for (const change of [
    f => ({ delivery: "queue" }), f => ({ prompt: { text: "x", files: [{}] } }),
    f => ({ prompt: { text: "x", agents: [{}] } }), f => ({ prompt: { text: "x", skills: [{}] } }),
    f => { f.session.parentID = "ses_parent" }, f => { f.session.time.busy = 5 },
    f => { f.session.model.variant = "high" }, f => ({ metadata: { [key]: {} } }),
  ]) {
    const f = await fixture(() => assert.fail("unexpected selector"))
    await assert.rejects(f.deliver({ ...admission(), ...change(f) }), /refused/)
  }
  const f = await fixture(() => assert.fail("unexpected selector"))
  await f.deliver(admission())
  await assert.rejects(f.deliver(admission("Second task", "msg_two")), /refused/)
  await assert.rejects(f.select(event()), /refused/)
})

test("stale, substituted, missing and reloaded messages fail before selection", async () => {
  for (const change of [
    f => f.messages.pop(), f => { f.messages[0].id = "msg_other" },
    f => { f.messages[0].text = "changed" }, f => { f.messages[0].metadata[key].nonce = "old" },
    f => f.messages.push({ type: "synthetic" }), f => f.messages.push({ type: "user", id: "msg_other" }),
  ]) {
    let calls = 0
    const f = await fixture(() => { calls++; return reply() })
    await f.deliver(admission())
    change(f)
    const request = event()
    await assert.rejects(f.select(request), /refused/)
    assert.deepEqual(request.model, anchor)
    assert.equal(calls, 0)
  }
  const first = await fixture(() => reply())
  await first.deliver(admission())
  await first.dispose()
  const next = await fixture(() => assert.fail("stale selection"))
  next.messages.push(...first.messages)
  await assert.rejects(next.select(event()), /refused/)
})

test("invalid output or unsupported native capabilities cannot override the anchor", async () => {
  for (const output of [
    reply({ schema: 2 }), reply({ model: "other/fast#low" }), reply({ model: allowed.complex }),
    reply({ effort: "high" }), reply({ mode: "resume" }), reply({ launched: true }),
    reply({ uncertain: true }), reply({ agent: "codex" }), reply({ extra: "private" }),
    Buffer.from("not JSON"), Buffer.from([255]), Buffer.from('{"schema":1,' + reply().toString().slice(1)),
  ]) {
    const f = await fixture(() => output)
    await f.deliver(admission())
    const request = event()
    await assert.rejects(f.select(request), /refused/)
    assert.deepEqual(request.model, anchor)
  }
  for (const change of [
    m => { m.enabled = false }, m => { m.variants = [] }, m => { m.capabilities.tools = false },
    m => { m.modelID = "gpt-5" }, m => { m.limit.context = 2048 },
  ]) {
    const f = await fixture(() => reply())
    await f.deliver(admission())
    change(f.data[0])
    const request = event()
    await assert.rejects(f.select(request), /refused/)
    assert.deepEqual(request.model, anchor)
  }
})

test("repeat primary requests recheck catalog identity and capabilities for the same prompt", async () => {
  for (const change of [
    data => data.splice(0, 1),
    data => data.push(structuredClone(data[0])),
    data => { data[0].providerID = "replacement" },
    data => { data[0].variants = data[0].variants.filter(v => v.id !== "low") },
    data => { data[1].enabled = false },
    data => { data[1].limit.context /= 2 },
  ]) {
    let calls = 0
    const f = await fixture(() => { calls++; return reply() })
    try {
      await f.deliver(admission())
      const first = event()
      await f.select(first)
      assert.deepEqual(first.model, { providerID: "dummy", id: "fast", variant: "low" })

      // Reordering and an unrelated retirement do not change the selected pair.
      f.data[2].enabled = false
      f.data.reverse()
      const reordered = event()
      await f.select(reordered)
      assert.deepEqual(reordered.model, first.model)
      f.data.reverse()

      const before = structuredClone(f.data)
      change(f.data)
      const stale = event()
      await assert.rejects(f.select(stale), /refused/)
      assert.deepEqual(stale.model, anchor)
      assert.deepEqual(f.session.model, anchor)

      // Restoring the catalog must not silently reopen a refused request.
      f.data.splice(0, f.data.length, ...before)
      await assert.rejects(f.select(event()), /refused/)
      assert.equal(calls, 3)
    } finally {
      await f.dispose()
    }
  }
})

test("a racing admission or changed delivery cannot apply a stale result", async () => {
  for (const change of [
    f => { f.messages[0].text = "changed" },
    f => f.deliver(admission("next", "msg_two")).catch(() => {}),
    f => f.dispose(),
  ]) {
    const f = await fixture(async () => { await change(f); return reply() })
    await f.deliver(admission())
    const request = event()
    await assert.rejects(f.select(request), /refused/)
    assert.deepEqual(request.model, anchor)
  }
})

test("a model change during either context read preserves the user's selection", async () => {
  for (const changeAt of [1, 2]) {
    let calls = 0
    const f = await fixture(() => { calls++; return reply() })
    try {
      await f.deliver(admission())
      const manual = { providerID: "dummy", id: "strong", variant: "high" }
      const read = f.host.session.context
      let reads = 0
      f.host.session.context = async input => {
        const messages = await read(input)
        if (++reads === changeAt) f.session.model = { ...manual }
        return messages
      }

      const request = event()
      await assert.rejects(f.select(request), /refused/)
      assert.equal(reads, changeAt)
      assert.equal(calls, changeAt - 1)
      assert.deepEqual(request.model, anchor)
      assert.deepEqual(f.session.model, manual)

      // Returning to the anchor must not revive the refused prompt.
      f.session.model = { ...anchor }
      await assert.rejects(f.select(event()), /refused/)
      assert.equal(calls, changeAt - 1)
    } finally {
      await f.dispose()
    }
  }
})

test("context refuses a manual selection change after resolution", async () => {
  for (const duringRead of [false, true]) {
    const f = await fixture(() => reply())
    try {
      const input = admission()
      await f.deliver(input)
      const request = event()
      await f.select(request)
      request.messages = [{
        role: "user", id: input.messageID, metadata: input.metadata,
        content: [{ type: "text", text: input.prompt.text }],
      }]
      const manual = { providerID: "dummy", id: "strong", variant: "high" }
      if (duringRead) {
        const get = f.host.session.get
        f.host.session.get = async args => {
          const session = await get(args)
          session.model = { ...manual }
          return session
        }
      } else {
        f.session.model = { ...manual }
      }
      const context = f.hooks.get("context")
      await assert.rejects(context(request), /refused/)
      assert.deepEqual(f.session.model, manual)
      assert.equal(request.model.id, "fast")
      f.session.model = { ...anchor }
      await assert.rejects(context(request), /refused/)
      await assert.rejects(f.select(event()), /refused/)
    } finally {
      await f.dispose()
    }
  }
})

test("a changed native request is refused before provider dispatch", async () => {
  for (const change of [
    request => { request.model = anchor },
    request => { request.messages[0].content[0].text = "modified" },
    request => { request.messages[0].id = "msg_other" },
  ]) {
    const f = await fixture(() => reply())
    const input = admission()
    await f.deliver(input)
    const request = event()
    await f.select(request)
    request.messages = [{
      role: "user", id: input.messageID, metadata: input.metadata,
      content: [{ type: "text", text: input.prompt.text }],
    }]
    change(request)
    await assert.rejects(f.hooks.get("context")(request), /refused/)
  }
})

test("explicit absolute paths and pinned hashes are required", async () => {
  for (const bad of [{ policy: "relative" }, { executableSHA256: "0".repeat(64) },
    { allowed: { ...allowed, complex: "another/strong" } }]) {
    await assert.rejects(fixture(() => reply(), bad), /refused/)
  }
})

test("mock child receives only exact stdin, with bounded output, timeout and cleanup", async () => {
  const config = { executable: resolve("preagent.exe"), policy: resolve("routing.preagent") }
  const prompt = "  --help\nprivate 🦀\r\n"
  for (const kind of ["ok", "overflow", "stderr", "exit", "timeout", "error"]) {
    const child = Object.assign(new EventEmitter(), {
      stdin: new PassThrough(), stdout: new PassThrough(), stderr: new PassThrough(),
      kill() { this.killed = true; this.emit("close", null, "SIGKILL") },
    })
    const start = (exe, args, options) => {
      assert.equal(exe, config.executable)
      assert.deepEqual(args, ["auto", "--policy", config.policy, "--json", "--dry-run", "--no-git", "--stdin"])
      assert.equal(options.shell, false)
      assert.deepEqual(options.env, {})
      child.stdin.on("data", data => assert.equal(data.toString(), prompt))
      queueMicrotask(() => {
        if (kind === "timeout") return
        if (kind === "error") return child.emit("error", new Error(prompt))
        if (kind === "stderr") return child.stderr.write(prompt)
        child.stdout.write(kind === "overflow" ? Buffer.alloc(4097) : reply())
        child.emit("close", kind === "exit" ? 1 : 0, null)
      })
      return child
    }
    const result = preview(config, prompt, start, 20)
    if (kind === "ok") assert.deepEqual(await result, reply())
    else {
      await assert.rejects(result, { message: "Preagent preview failed" })
      if (kind !== "exit") assert.equal(child.killed, true)
    }
  }
})

test("optional local CLI dry run through the same adapter", { skip: !process.env.PREAGENT_PROOF_EXE }, async t => {
  const executable = resolve(process.env.PREAGENT_PROOF_EXE)
  const directory = await mkdtemp(resolve(tmpdir(), "preagent-proof-"))
  const path = resolve(directory, "routing.preagent")
  await writeFile(path, policy, { flag: "wx" })
  t.after(async () => { await unlink(path); await rmdir(directory) })
  const f = await fixture(preview, { executable, policy: path,
    executableSHA256: sha(await readFile(executable)), policySHA256: sha(policy) })
  const request = event()
  await f.deliver(admission("Fix authentication regression\r\nPrivate 🦀"))
  await f.select(request)
  assert.deepEqual(request.model, { providerID: "dummy", id: "strong", variant: "high" })
})
