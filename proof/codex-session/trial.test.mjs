import test from "node:test"
import assert from "node:assert/strict"
import { bounded, checkIsolation, frames, rpc, safeFailure, wire } from "./trial.mjs"

const prompts = ["Fix a README typo", 'Fix authentication vulnerability\r\nKeep "権限" unchanged & verify.']
const models = ["gpt-6.2-sol", "gpt-6.2-astra"]
const efforts = ["low", "high"]
const select = text => {
  const i = prompts.indexOf(text)
  assert.notEqual(i, -1)
  return { schema: 1, agent: "codex", tier: ["simple", "complex"][i],
    model: models[i], effort: efforts[i], uncertain: false, mode: "new", launched: false }
}
const requestBody = i => ({
  model: models[i], reasoning: { effort: efforts[i] }, stream: true,
  input: prompts.slice(0, i + 1).map(text => ({
    type: "message", role: "user", content: [{ type: "input_text", text }],
  })),
})
const post = (mock, body, headers = {}) => mock.accept("POST", "/v1/responses", headers, body)

function harness({ alter = () => {}, choose = select, idleFirst = false, framed = false } = {}) {
  const calls = [], mock = wire()
  let index = 0
  const threadId = "exact-thread"
  const thread = { id: threadId, modelProvider: "mock_provider", ephemeral: true,
    status: { type: "idle" }, cwd: "/lab" }
  const client = rpc(msg => {
    calls.push(msg)
    const reply = result => ({ id: msg.id, result })
    const notify = (method, params) => ({ method, params })
    let events
    switch (msg.method) {
      case "initialize": events = [reply({})]; break
      case "initialized": return
      case "model/list":
        events = [reply({ data: models.map((model, i) => ({
          model, hidden: false, supportedReasoningEfforts: [{ reasoningEffort: efforts[i] }],
        })) })]
        break
      case "thread/start":
        events = [notify("thread/started", { thread }),
          reply({ thread, model: models[0], modelProvider: "mock_provider",
            approvalPolicy: "never", sandbox: { type: "readOnly" } })]
        break
      case "turn/start": {
        const i = index++
        const turn = { id: "turn-" + i, status: "inProgress", items: [], error: null }
        const status = type => notify("thread/status/changed", { threadId,
          status: type === "active" ? { type, activeFlags: [] } : { type } })
        const complete = notify("turn/completed", { threadId, turn: { ...turn, status: "completed" } })
        events = [status("active"), notify("turn/started", { threadId, turn }),
          ...(idleFirst ? [status("idle"), complete, reply({ turn })] :
            [reply({ turn }), complete, status("idle")])]
        post(mock, requestBody(i))
        break
      }
      default: throw new Error("unexpected request")
    }
    alter(msg, events)
    if (framed) feed(Buffer.from(events.map(event => JSON.stringify(event) + "\n").join("")))
    else for (const event of events) client.receive(event)
  })
  const feed = frames(client.receive)
  return { calls, run: () => client.run("/lab", choose, mock), verify: client.verify }
}

for (const idleFirst of [false, true]) {
  test("same thread, exact requests, idle first = " + idleFirst, async () => {
    const { run, calls, verify } = harness({ idleFirst })
    await run()
    verify()
    assert.deepEqual(calls.map(c => c.method),
      ["initialize","initialized","model/list","thread/start","turn/start","turn/start"])
    assert.deepEqual(calls.slice(-2), prompts.map((text, i) => ({
      id: 4 + i, method: "turn/start", params: {
        threadId: "exact-thread", input: [{ type: "text", text }], model: models[i], effort: efforts[i],
      },
    })))
    await assert.rejects(run)
  })
}

test("unsupported policy or capability produces no start", async () => {
  for (const options of [
    { choose: text => ({ ...select(text), launched: true }) },
    { choose: text => ({ ...select(text), agent: "claude" }) },
    { alter: (msg, events) => {
      if (msg.method === "model/list") events[0].result.data[1].supportedReasoningEfforts = []
    } },
    { alter: (msg, events) => {
      if (msg.method === "thread/start") events[1].result.thread.status = { type: "active" }
    } },
  ]) {
    const { run, calls } = harness(options)
    await assert.rejects(run)
    assert.equal(calls.filter(c => c.method === "turn/start").length, 0)
  }
})

for (const [name, alter] of [
  ["wrong RPC id", events => { events[2].id++ }],
  ["bad ack before completion", events => {
    events[2].result.turn = { id: "other", status: "completed", items: [] }
    events.length = 3
  }],
  ["rejected", events => { events[2] = { id: 4, error: { code: -1 } } }],
  ["duplicate ack", events => { events.push(events[2]) }],
  ["wrong turn", events => { events[3].params.turn.id = "other" }],
  ["wrong thread", events => { events[3].params.threadId = "other" }],
  ["failed completion", events => { events[3].params.turn.status = "failed" }],
  ["unknown status", events => { events[4].params.status.type = "notLoaded" }],
  ["approval", events => { events.push({ id: 10, method: "item/commandExecution/requestApproval" }) }],
  ["steering", events => { events.push({ method: "turn/steer", params: {} }) }],
  ["tool item", events => { events[3].params.turn.items = [{ type: "commandExecution" }] }],
]) {
  test(name + " stops without retry", async () => {
    const { run, calls } = harness({ alter: (msg, events) => {
      if (msg.method === "turn/start") alter(events)
    } })
    await assert.rejects(bounded(run, () => {}, 200), error => error.message !== "deadline")
    assert.equal(calls.filter(c => c.method === "turn/start").length, 1)
    assert.ok(!calls.some(c => c.method === "turn/steer"))
  })
}

test("timeout without both completion and idle always cleans up", async () => {
  for (const missing of [2, 3, 4]) {
    let cleanup = 0
    const { run, calls } = harness({ alter: (msg, events) => {
      if (msg.method === "turn/start") events.splice(missing, 1)
    } })
    await assert.rejects(bounded(run, () => { cleanup++ }, 15), /deadline/)
    assert.equal(cleanup, 1)
    assert.equal(calls.filter(c => c.method === "turn/start").length, 1)
  }
})

test("cleanup on success and failure", async () => {
  let calls = 0
  const cleanup = () => { calls++ }
  await bounded(harness().run, cleanup)
  await assert.rejects(bounded(harness({ choose: () => null }).run, cleanup))
  assert.equal(calls, 2)
})

test("provider accepts exactly two ordered requests and text-only SSE", () => {
  const mock = wire()
  for (const i of [0, 1]) {
    mock.arm(i)
    const sse = post(mock, requestBody(i))
    const events = sse.trim().split("\n\n").map(frame => JSON.parse(frame.split("\ndata: ")[1]))
    assert.deepEqual(events.map(e => e.type),
      ["response.created", "response.output_item.done", "response.completed"])
    assert.equal(events[1].item.role, "assistant")
    assert.equal(events[1].item.type, "message")
    assert.equal(events[0].response.id, "resp-" + (i + 1))
    assert.equal(events[2].response.id, events[0].response.id)
    mock.verify(i + 1)
  }
  assert.throws(() => post(mock, requestBody(1)))
  assert.throws(() => mock.arm(2))
})

test("reject wrong model, effort, prompt bytes, history, headers, path and duplicates", () => {
  for (const mutate of [
    b => { b.model = models[0] },
    b => { b.reasoning.effort = "low" },
    b => { b.input[1].content[0].text = prompts[1].replace("\r\n", "\n") },
    b => { b.input.reverse() },
    b => { b.input.shift() },
    b => { b.input.push(b.input[1]) },
  ]) {
    const mock = wire()
    mock.arm(0)
    post(mock, requestBody(0))
    mock.arm(1)
    const body = requestBody(1)
    mutate(body)
    assert.throws(() => post(mock, body))
  }
  const mock = wire()
  assert.throws(() => post(mock, requestBody(0)))
  mock.arm(0)
  for (const name of ["authorization","Proxy-Authorization","x-api-key","cookie"]) {
    assert.throws(() => post(mock, requestBody(0), { [name]: "dummy" }))
  }
  assert.throws(() => mock.accept("GET", "/v1/responses", {}, requestBody(0)))
  assert.throws(() => mock.accept("POST", "/v1/responses?x", {}, requestBody(0)))
  post(mock, requestBody(0))
  assert.throws(() => post(mock, requestBody(0)))
})

test("partial UTF-8, combined JSONL, malformed, oversized and truncated input", () => {
  const actual = []
  const feed = frames(x => actual.push(x))
  const bytes = Buffer.from(JSON.stringify(prompts) + "\n{}\n")
  for (const b of bytes) feed(Buffer.from([b]))
  assert.deepEqual(actual, [prompts, {}])
  for (const bytes of [Buffer.from("{}\nBAD\n"), Buffer.from([255,10]), Buffer.alloc(262145)]) {
    assert.throws(() => frames(() => {})(bytes))
  }
  feed.end()
  feed(Buffer.from('{"partial":'))
  assert.throws(() => feed.end(), e => safeFailure(e).includes("reason=frame-truncated"))
  assert.equal(actual.length, 2)
})

test("namespace gate denies inherited privileges or a route out", () => {
  const facts = {
    host: "net:[1]", current: "net:[2]", uid: 1000, pid: 1,
    status: "NoNewPrivs: 1\n" + ["Inh","Prm","Eff","Bnd","Amb"].map(k => "Cap" + k + ": 0000").join("\n"),
    links: [{ ifname: "lo", flags: ["UP","LOOPBACK"] }], routes: [{ dev: "lo" }],
  }
  checkIsolation(facts)
  for (const change of [
    { pid: 2 }, { uid: 0 }, { current: facts.host }, { links: [...facts.links, { ifname: "eth0" }] },
    { routes: [{ dev: "lo", dst: "default" }] }, { routes: [{ dev: "eth0" }] },
    { status: facts.status.replace("CapEff: 0000", "CapEff: 0001") },
    { status: facts.status.replace("NoNewPrivs: 1", "NoNewPrivs: 0") },
  ]) assert.throws(() => checkIsolation({ ...facts, ...change }))
})

const startup = {
  method: "remoteControl/status/changed", emittedAtMs: 1234,
  params: { status: "disabled", installationId: "local", serverName: "test", environmentId: null },
}

test("pinned stdio startup snapshot may share either JSONL chunk", async () => {
  for (const method of ["initialize", "model/list"]) {
    const { run, verify } = harness({ framed: true, alter: (msg, events) => {
      if (msg.method === method) events.splice(method === "initialize" ? 1 : 0, 0, startup)
    } })
    await run()
    verify()
  }
})

test("only one disabled startup snapshot with no remote identity is accepted", async () => {
  const changed = params => ({ ...startup, params: { ...startup.params, ...params } })
  for (const [method, position, notifications] of [
    ["initialize", 0, [startup]],
    ["model/list", 0, [startup, startup]],
    ["model/list", 1, [startup]],
    ["thread/start", 0, [startup]],
    ...["connected", "connecting", "errored", "unknown"].map(status =>
      ["model/list", 0, [changed({ status })]]),
    ["model/list", 0, [changed({ installationId: "" })]],
    ["model/list", 0, [changed({ serverName: null })]],
    ["model/list", 0, [changed({ environmentId: "remote" })]],
    ["model/list", 0, [changed({ extra: true })]],
  ]) {
    const { run, calls } = harness({ framed: true, alter: (msg, events) => {
      if (msg.method === method) events.splice(position, 0, ...notifications)
    } })
    await assert.rejects(run, e => safeFailure(e).includes("reason=remote-control-status"))
    assert.ok(!calls.some(c => c.method === "turn/start"))
  }
})

test("catalog errors and unexpected frames produce only safe labels", async () => {
  const secret = "PRIVATE-ID-AND-TEXT"
  for (const [event, expected] of [
    [{ id: 2, error: { code: -32602, message: secret } }, "rpc-error-32602"],
    [{ id: 2, error: { code: -987654, data: secret } }, "rpc-error-other"],
    [{ id: secret, result: {} }, "rpc-id"],
    [{ id: 2, result: {}, error: {} }, "rpc-result"],
    [{ method: secret, params: { text: secret } }, "unexpected-notification"],
    [{ method: "account/updated", params: { authMode: secret } }, "account-update"],
    [{ method: "configWarning", params: { message: secret } }, "config-warning"],
    [{ id: secret, method: "item/commandExecution/requestApproval", params: {} }, "server-request"],
    [{ id: 2, result: { data: [] } }, "catalog-model"],
    [null, "rpc-envelope"],
  ]) {
    const { run, calls } = harness({ framed: true, alter: (msg, events) => {
      if (msg.method === "model/list") events[0] = event
    } })
    await assert.rejects(run, e => {
      const output = safeFailure(e)
      assert.ok(output.includes("reason=" + expected))
      assert.ok(!output.includes(secret) && !output.includes("987654"))
      return true
    })
    assert.ok(!calls.some(c => c.method === "thread/start"))
  }
})

test("frame diagnostics distinguish UTF-8, JSON, size and truncation", () => {
  for (const [bytes, reason] of [
    [Buffer.from([255, 10]), "frame-utf8"],
    [Buffer.from("PRIVATE\n"), "frame-json"],
    [Buffer.alloc(262145), "frame-size"],
    [Buffer.from("PRIVATE"), "frame-truncated"],
  ]) {
    const feed = frames(() => {})
    assert.throws(() => { feed(bytes); feed.end() }, e => {
      const output = safeFailure(e)
      return output.includes("reason=" + reason) && !output.includes("PRIVATE")
    })
  }
})
