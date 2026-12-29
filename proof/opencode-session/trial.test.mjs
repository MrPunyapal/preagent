import test from "node:test"
import assert from "node:assert/strict"
import { configFor, exercise, inspectRequest, verifyIsolation, waitForPlugin } from "./trial.mjs"

const origin = "http://127.0.0.1:12345"
const sessionID = "ses_mock"
const work = "/tmp/proof space & test/work"
const local = { type: "local", path: "/tmp/proof space & test/plugin" }
const target = { id: "preagent-session-proof", source: local, state: { status: "active" } }
const unrelated = { id: "other", source: { type: "builtin" }, state: { status: "active" } }
const paths = { plugin: "E:/lab/plugin", policy: "E:/lab/policy", preagent: "E:/lab/preagent.exe" }
const clean = { host: "net:[10]", current: "net:[11]", uid: 1001, capabilities: true, noNewPrivs: true,
  links: [{ ifname: "lo", flags: ["UP", "LOOPBACK"] }], routes: [{ dev: "lo", dst: "127.0.0.0/8" }] }

test("isolation fails closed for any missing or unsafe fact", () => {
  verifyIsolation(clean)
  for (const invalid of [
    { current: clean.host }, { host: undefined }, { uid: 0 }, { capabilities: false }, { noNewPrivs: false },
    { links: [] }, { links: [{ ifname: "lo", flags: ["LOOPBACK"] }] },
    { links: [...clean.links, { ifname: "eth0", flags: [] }] },
    { routes: [{ dev: "eth0", dst: "10.0.0.0/8" }] }, { routes: [{ dev: "lo", dst: "default" }] },
    { routes: [{ dev: "lo", gateway: "10.0.0.1" }] },
  ]) assert.throws(() => verifyIsolation({ ...clean, ...invalid }))
})

test("configuration is session-scoped, dummy-only and denies tools", () => {
  const config = configFor(paths, sessionID, origin, "two-turns")
  assert.deepEqual(Object.keys(config.providers), ["dummy"])
  assert.equal(config.plugins[0].options.sessionID, sessionID)
  assert.equal(config.providers.dummy.settings.baseURL, origin)
  assert.equal(config.providers.dummy.settings.apiKey, "dummy-loopback-only")
  assert.equal(config.permissions[0].effect, "deny")
  assert.equal(config.update, "disable")
  assert.equal(config.share, "disabled")
  assert.deepEqual(config.providers.dummy.models.fast.variants[0].headers, { "x-variant": "low" })
  assert.equal(configFor(paths, sessionID, origin, "bad-variant").providers.dummy.models.fast.variants[0].id, "other")
  for (const url of ["https://127.0.0.1:123", "http://localhost:123", "http://127.0.0.1:123/other"])
    assert.throws(() => configFor(paths, sessionID, url, "two-turns"))
})

const expected = { text: "  hello\r\n🦀", model: "fast", variant: "low" }
const headers = { authorization: "Bearer dummy-loopback-only", "x-variant": "low" }
const body = { stream: true, model: "fast", reasoning: { effort: "low" },
  input: [{ role: "user", content: [{ type: "input_text", text: expected.text }] }] }
test("dummy response requires exact model, variant, effort, prompt and authorization", () => {
  const check = (h, b, e = expected) => inspectRequest("POST", "/responses", h, b, e, [])
  assert.match(check(headers, body), /response.completed/)
  for (const [h, b] of [
    [{ ...headers, authorization: "other" }, body], [{ ...headers, "x-variant": "medium" }, body],
    [headers, { ...body, reasoning: { effort: "high" } }], [headers, { ...body, model: "base" }],
    [headers, { ...body, input: [{ role: "user", content: expected.text.trim() }] }],
    [headers, { ...body, input: [...body.input, ...body.input] }],
  ]) assert.throws(() => check(h, b))
  assert.throws(() => inspectRequest("GET", "/responses", headers, body, expected, []))
  assert.throws(() => inspectRequest("POST", "/other", headers, body, expected, []))
  assert.throws(() => inspectRequest("POST", "/responses", headers, body, undefined, []))
})

test("cold inventory waits for the exact local plugin, even with unrelated active entries", async () => {
  let now = 0
  const snapshots = [[], [unrelated], [unrelated, target]]
  const api = async (method, path, _, __, signal) => {
    assert.equal(method, "GET")
    assert.equal(path, "/api/plugin?location[directory]=" + encodeURIComponent(work))
    assert.ok(signal instanceof AbortSignal)
    return { value: { location: { directory: work }, data: snapshots.shift() } }
  }
  await waitForPlugin(api, work, local.path, () => now, async ms => { now += ms })
  assert.equal(now, 50)
  assert.equal(snapshots.length, 0)
})

test("known failures, wrong source and late inventory fail without exposing server details", async () => {
  const failed = { status: "failed", error: "private diagnostic" }
  for (const data of [
    [{ ...target, state: failed }], [{ source: local, state: failed }],
    [{ ...target, source: unrelated.source }], [target, target],
  ]) {
    let reads = 0
    await assert.rejects(waitForPlugin(async () => {
      reads++
      return { value: { location: { directory: work }, data } }
    }, work, local.path), { message: "trial check failed" })
    assert.equal(reads, 1)
  }
  let time = 0
  await assert.rejects(waitForPlugin(async () => {
    time = 5000
    return { value: { location: { directory: work }, data: [target] } }
  }, work, local.path, () => time))
})

test("unrelated inventory expires at five seconds without starting a session", async () => {
  let now = 0
  let reads = 0
  await assert.rejects(waitForPlugin(async () => {
    reads++
    return { value: { location: { directory: work }, data: [unrelated] } }
  }, work, local.path, () => now, async ms => { now += ms }), /deadline/)
  assert.equal(now, 5000)
  assert.equal(reads, 200)
})

function mock(scenario, fault) {
  const config = configFor(paths, sessionID, origin, scenario)
  let wanted, info, calls = 0, tampered = false, restarted = false, inbox = []
  const history = []
  const provider = {
    origin, expect: item => { wanted = item },
    check: count => assert.equal(calls, count),
  }
  const route = "/api/session/" + sessionID
  const api = async (method, path, payload) => {
    const ok = data => ({ status: 200, value: { data, location: { directory: work } } })
    if (path.startsWith("/api/") && !path.startsWith("/api/session") && !path.startsWith("/api/experimental")) {
      const url = new URL(path, origin)
      assert.equal(url.searchParams.get("location[directory]"), work)
      path = url.pathname
      if (fault === path) return { value: { location: { directory: "/wrong" }, data: [] } }
    }
    if (path === "/api/plugin") return ok([target])
    if (path === "/api/provider") return ok([{ id: "dummy", ...config.providers.dummy }])
    if (path === "/api/model") return ok(Object.entries(config.providers.dummy.models).map(([id, model]) =>
      ({ ...model, id, providerID: "dummy", enabled: true })))
    if (path === "/api/session" && method === "POST") {
      assert.equal(payload.id, sessionID)
      info = structuredClone(payload)
      return ok(info)
    }
    if (path === route) return ok(info)
    if (path === route + "/inbox") return ok(inbox)
    if (path === route + "/context") return ok(history)
    if (path === "/api/session/active") return ok({})
    if (path === "/api/experimental/session/" + sessionID + "/wait") return { status: 204 }
    assert.equal(path, route + "/prompt")
    const metadata = { "preagent.route.v1": { messageID: payload.id } }
    if (scenario === "queued") {
      assert.equal(payload.delivery, "queue")
      return { status: 500 }
    }
    if (scenario === "reload" && !restarted) {
      assert.equal(payload.resume, false)
      inbox = [{ id: payload.id, payload: { metadata } }]
      return ok(inbox[0])
    }
    if (scenario !== "two-turns") {
      if (scenario === "changed-policy") assert.equal(tampered, true)
      if (scenario === "reload") assert.equal(payload.id, inbox[0].id)
      info.outcome = "failed"
      if (fault === "fallback") calls++
      return ok({ id: payload.id })
    }
    assert.equal(wanted.text, payload.text)
    history.push({ type: "user", id: payload.id, text: payload.text, metadata })
    history.push({ type: "assistant", model: { providerID: "dummy", id: wanted.model, variant: wanted.variant } })
    info.outcome = "succeeded"
    calls++
    if (fault === "anchor") info.model = history.at(-1).model
    if (fault === "changed") history.at(-2).text = "modified"
    return ok({ id: payload.id })
  }
  return { scenario, sessionID, provider, api, work, plugin: local.path,
    refusal: async () => scenario === "queued" ? "prompt" : "experimental.model.resolve",
    tamper: async () => { tampered = true }, restart: async () => { restarted = true; return api } }
}

test("the client checks two sequential turns and four negative scenarios using only in-memory responses", async () => {
  for (const scenario of ["two-turns", "changed-policy", "bad-variant", "queued", "reload"])
    assert.equal(await exercise(mock(scenario)), scenario === "two-turns" ? 2 : 0)
})

test("fallback, changed anchor and changed stored text invalidate the proof", async () => {
  await assert.rejects(exercise(mock("changed-policy", "fallback")))
  await assert.rejects(exercise(mock("two-turns", "anchor")))
  await assert.rejects(exercise(mock("two-turns", "changed")))
  await assert.rejects(exercise({ ...mock("queued"), refusal: async () => undefined }))
})

test("wrong location on any inventory read stops before session creation", async () => {
  for (const name of ["plugin", "provider", "model"]) {
    const f = mock("two-turns", "/api/" + name)
    const api = f.api
    let created = false
    f.api = (...args) => {
      if (args[0] === "POST") created = true
      return api(...args)
    }
    await assert.rejects(exercise(f), { message: "trial check failed" })
    assert.equal(created, false)
  }
})
