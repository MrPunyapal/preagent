import { spawn, execFileSync } from "node:child_process"
import { createHash } from "node:crypto"
import { createServer } from "node:http"
import { readFileSync, writeFileSync, mkdirSync, realpathSync } from "node:fs"
import { join } from "node:path"
import { fileURLToPath } from "node:url"
import { isDeepStrictEqual } from "node:util"

const provider = "mock_provider"
const fixtures = [
  { tier: "simple", model: "gpt-6.2-sol", effort: "low", text: "Fix a README typo" },
  { tier: "complex", model: "gpt-6.2-astra", effort: "high",
    text: 'Fix authentication vulnerability\r\nKeep "権限" unchanged & verify.' },
]
const policy = [
  "agent=codex", "simple_model=gpt-6.2-sol", "simple_effort=low",
  "standard_model=gpt-6.2-sol", "standard_effort=medium",
  "complex_model=gpt-6.2-astra", "complex_effort=high", "",
].join("\n")
let stage = "prepare"
const checkpoint = value => { stage = value; console.log("CHECKPOINT " + value) }
const check = (ok, stage) => { if (!ok) throw new Error(stage) }
// Only locally assigned labels can reach the public diagnostic. Never log a
// server method, request ID, error message, payload or identifier verbatim.
const labels = new WeakMap()
function diagnostic(label) {
  const error = new Error("proof failed")
  labels.set(error, label)
  return error
}
// Exact pinned v0.180.0 startup summaries only. Dynamic summaries may contain
// paths and account data. Never emit the summary, details, path or range.
function warningLabel(summary) {
  switch (summary) {
    case "Invalid configuration; using defaults.": return "config-invalid"
    case "Error parsing rules; custom rules not applied.": return "config-rules"
    case "Codex rebuilt its local database": return "config-db-recovery"
    case "Codex could not find bubblewrap on PATH. " +
      "Install bubblewrap with your OS package manager. " +
      "See the sandbox prerequisites: " +
      "https://developers.openai.com/codex/concepts/sandboxing#prerequisites. " +
      "Codex will use the bundled bubblewrap in the meantime.": return "config-bwrap-missing"
    case "Codex's Linux sandbox uses bubblewrap and needs access to create user namespaces.":
      return "config-bwrap-user-namespace"
    case "Codex's Linux sandbox uses bubblewrap, which is not supported on WSL1 " +
      "because WSL1 cannot create the required user namespaces. " +
      "Use WSL2 for sandboxed shell commands.": return "config-bwrap-wsl1"
    default: return "config-warning"
  }
}

export const safeFailure = error => {
  const frame = [...String(error?.stack ?? "").matchAll(/trial\.mjs:(\d+):(\d+)/g)].slice(0, 3).map(m => m[1] + ":" + m[2])
  const name = ["Error", "TypeError", "SyntaxError", "RangeError", "AbortError"].includes(error?.name) ? error.name : "other"
  const label = labels.get(error)
  return "FAIL stage=" + stage + " type=" + name + (label ? " reason=" + label : "") + (frame.length ? " frames=" + frame.join(",") : "")
}
const record = value => value && typeof value === "object" && !Array.isArray(value)
const validId = id => typeof id === "string" && id.trim().length > 0
const decode = bytes => JSON.parse(new TextDecoder("utf-8", { fatal: true }).decode(bytes))

// No host or listener starts on import. Both isolation and byte pins are mandatory.
export function checkIsolation({ host, current, uid, status, links, routes, pid }) {
  check(/^net:\[\d+\]$/.test(host) && /^net:\[\d+\]$/.test(current) &&
    current !== host && pid === 1 && uid > 0, "namespace")
  check(/^NoNewPrivs:\s+1$/m.test(status) && ["Inh","Prm","Eff","Bnd","Amb"].every(
    key => new RegExp("^Cap" + key + ":\\s+0+$", "m").test(status)), "privileges")
  check(links.length === 1 && links[0].ifname === "lo" && links[0].flags.includes("UP") &&
    links[0].flags.includes("LOOPBACK") && routes.every(r => r.dev === "lo" &&
    r.dst !== "default" && !r.gateway && !r.nexthops), "routes")
}

function gate() {
  check(process.platform === "linux" && process.arch === "x64" && process.argv.length === 3 &&
    process.argv[2] === "--approved-isolated-namespace" &&
    process.env.PREAGENT_PROOF_APPROVED === "offline-netns", "approval")
  const run = (binary, args) => execFileSync(binary, args, {
    env: { PATH: "/usr/bin:/bin" }, encoding: "utf8", timeout: 3000, maxBuffer: 65536,
  }).trim()
  const ip = (...args) => JSON.parse(run("/usr/sbin/ip", ["-j", ...args]))
  checkIsolation({
    host: process.env.PREAGENT_HOST_NETNS, current: run("/usr/bin/readlink", ["/proc/self/ns/net"]),
    pid: process.pid, uid: process.getuid(), status: readFileSync("/proc/self/status", "utf8"),
    links: ip("link", "show"), routes: [...ip("-4", "route", "show", "table", "all"),
      ...ip("-6", "route", "show", "table", "all")],
  })
}

export function wire() {
  let pending, count = 0
  return {
    arm(index) {
      check(!pending && index === count && fixtures[index], "unexpected turn")
      pending = fixtures[index]
    },
    accept(method, path, headers, body) {
      check(pending && method === "POST" && path === "/v1/responses" &&
        !Object.keys(headers).some(k => /auth|cookie|api[-_]?key|token/i.test(k)), "provider request")
      check(body.model === pending.model && body.reasoning?.effort === pending.effort &&
        body.stream === true && Array.isArray(body.input), "provider selection")
      const users = body.input.filter(item => item.role === "user")
      check(users.length === count + 1 && users.every((item, i) =>
        item.type === "message" && item.content?.length === 1 &&
        item.content[0].type === "input_text" && item.content[0].text === fixtures[i].text),
        "provider text")
      pending = undefined
      const id = "resp-" + (++count)
      const events = [
        { type: "response.created", response: { id } },
        { type: "response.output_item.done", item: { type: "message", role: "assistant",
          id: "msg-" + count, content: [{ type: "output_text", text: "Done" }] } },
        { type: "response.completed", response: { id, usage: { input_tokens: 0,
          input_tokens_details: null, output_tokens: 0, output_tokens_details: null, total_tokens: 0 } } },
      ]
      return events.map(e => "event: " + e.type + "\ndata: " + JSON.stringify(e) + "\n\n").join("")
    },
    verify(n) { check(!pending && count === n, "provider count") },
  }
}

export function frames(receive) {
  let buffered = Buffer.alloc(0), total = 0
  const feed = chunk => {
    total += chunk.length
    if (total > 4 * 1024 * 1024) throw diagnostic("stdout-limit")
    buffered = Buffer.concat([buffered, chunk])
    let end
    while ((end = buffered.indexOf(10)) !== -1) {
      if (end === 0 || end > 256 * 1024) throw diagnostic("frame-size")
      let message
      try { message = decode(buffered.subarray(0, end)) }
      catch (error) {
        throw diagnostic(error instanceof SyntaxError ? "frame-json" : "frame-utf8")
      }
      receive(message)
      buffered = buffered.subarray(end + 1)
    }
    if (buffered.length > 256 * 1024) throw diagnostic("frame-size")
  }
  feed.end = () => { if (buffered.length) throw diagnostic("frame-truncated") }
  return feed
}

export function rpc(send) {
  let nextId = 1, awaiting, active, thread, failed, done = false
  const seen = new Set()
  let disabledStatus = false
  function fail(error) {
    failed ??= labels.has(error) ? error : diagnostic("rpc-state")
    awaiting?.reject(failed)
    active?.reject(failed)
  }
  function receive(msg) {
    try { dispatch(msg) } catch (error) { fail(error); throw failed }
  }
  function dispatch(msg) {
    if (failed || !record(msg)) throw diagnostic("rpc-envelope")
    if ("id" in msg) {
      if ("method" in msg) throw diagnostic("server-request")
      if (!awaiting || msg.id !== awaiting.id) throw diagnostic("rpc-id")
      if ("error" in msg && !("result" in msg) && record(msg.error)) {
        const code = msg.error.code
        const known = [-32700, -32600, -32601, -32602, -32603, -32000]
        throw diagnostic(known.includes(code) ? "rpc-error-" + String(-code) : "rpc-error-other")
      }
      if (!record(msg.result) || "error" in msg) throw diagnostic("rpc-result")
      if (active) {
        const turn = msg.result.turn
        check(validId(turn?.id) && turn.status === "inProgress" && turn.error == null &&
          Array.isArray(turn.items) && turn.items.every(allowedItem) &&
          (!active.id || active.id === turn.id) && !seen.has(turn.id), "turn ack")
        active.id = turn.id
      }
      const request = awaiting
      awaiting = undefined
      request.resolve(msg.result)
      return
    }
    const p = msg.params
    if (!record(p) || typeof msg.method !== "string" || "result" in msg || "error" in msg) {
      throw diagnostic("notification-envelope")
    }
    if (msg.method === "configWarning") throw diagnostic(warningLabel(p.summary))
    // v0.180.0 finish_json_initialize sends this snapshot after the initialize
    // reply and before processing model/list. Never accept an enabled session.
    if (msg.method === "remoteControl/status/changed") {
      const opening = (nextId === 2 && !awaiting) || (nextId === 3 && awaiting?.id === 2)
      if (!opening || disabledStatus || p.status !== "disabled" || p.environmentId != null ||
          !validId(p.installationId) || !validId(p.serverName) ||
          !Object.keys(p).every(k => ["status", "installationId", "serverName", "environmentId"].includes(k))) {
        throw diagnostic("remote-control-status")
      }
      disabledStatus = true
      return
    }
    if (msg.method === "thread/started") {
      check(!active && !done && validId(p.thread?.id) && (!thread || thread === p.thread.id),
        "thread notification")
      thread = p.thread.id
      return
    }
    if (msg.method === "thread/status/changed") {
      if (!thread && awaiting?.id === 3 && validId(p.threadId)) thread = p.threadId
      check(thread && p.threadId === thread, "thread status")
      if (!active) {
        check(p.status?.type === "idle", "unexpected status")
        return
      }
      if (p.status?.type === "active") {
        check(!active.idle && p.status.activeFlags?.length === 0, "active status")
        active.running = true
      } else {
        check(p.status?.type === "idle" && active.running && !active.idle, "idle status")
        active.idle = true
      }
    } else {
      if (!active || p.threadId !== thread) {
        if (msg.method === "account/updated") throw diagnostic("account-update")
        if (msg.method === "error") throw diagnostic("server-error")
        throw diagnostic("unexpected-notification")
      }
      if (msg.method === "turn/started" || msg.method === "turn/completed") {
        const started = msg.method === "turn/started"
        check(validId(p.turn?.id) && p.turn.status === (started ? "inProgress" : "completed") &&
          p.turn.error == null && Array.isArray(p.turn.items) &&
          p.turn.items.every(allowedItem), "turn status")
        check(started ? !active.started : active.started && !active.completed, "turn order")
        check(!active.id || active.id === p.turn.id, "turn id")
        active.id = p.turn.id
        if (started) active.started = true
        else active.completed = true
      } else {
        check(active.started && p.turnId === active.id && !active.completed, "item turn")
        if (msg.method === "item/started" || msg.method === "item/completed") {
          check(allowedItem(p.item), "unexpected item")
        } else {
          check(["item/agentMessage/delta", "thread/tokenUsage/updated", "item/reasoning/textDelta",
            "item/reasoning/summaryTextDelta", "item/reasoning/summaryPartAdded"].includes(msg.method),
            "unexpected notification")
        }
      }
    }
    if (active?.completed && active.idle) active.resolve()
  }

  function request(method, params) {
    if (failed) throw failed
    check(!awaiting && !done, "RPC state")
    const id = nextId++
    return new Promise((resolve, reject) => {
      awaiting = { id, resolve, reject }
      send({ id, method, params })
    })
  }

  async function run(cwd, select, providerWire, startupOnly = false) {
    check(nextId === 1, "duplicate run")
    checkpoint("initialize")
    await request("initialize", { clientInfo: { name: "preagent_proof", version: "1" } })
    if (failed) throw failed
    send({ method: "initialized" })
    checkpoint("verify-catalog")
    const catalog = await request("model/list", { modelProvider: provider, limit: 100 })
    if (failed) throw failed
    if (!Array.isArray(catalog.data) || catalog.nextCursor != null) throw diagnostic("catalog-shape")
    for (const entry of fixtures) {
      const models = catalog.data.filter(m => m.model === entry.model && !m.hidden)
      if (models.length !== 1) throw diagnostic("catalog-model")
      if (!Array.isArray(models[0].supportedReasoningEfforts) ||
          !models[0].supportedReasoningEfforts.some(e => e?.reasoningEffort === entry.effort)) {
        throw diagnostic("catalog-effort")
      }
    }
    if (startupOnly) { done = true; return }
    checkpoint("create-ephemeral-thread")
    const start = await request("thread/start", {
      cwd, ephemeral: true, modelProvider: provider, model: fixtures[0].model,
      approvalPolicy: "never", sandbox: "read-only",
    })
    check(validId(start.thread?.id) && (!thread || thread === start.thread.id) &&
      start.modelProvider === provider && start.thread.modelProvider === provider &&
      start.model === fixtures[0].model && start.thread.ephemeral === true &&
      start.thread.status?.type === "idle" && start.thread.cwd === cwd &&
      start.approvalPolicy === "never" && start.sandbox?.type === "readOnly", "thread")
    thread = start.thread.id
    for (const [i, expected] of fixtures.entries()) {
      checkpoint("policy-selection-" + (i + 1))
      const choice = await select(expected.text)
      check(!failed && isDeepStrictEqual(choice, {
        schema: 1, agent: "codex", tier: expected.tier, model: expected.model,
        effort: expected.effort, uncertain: false, mode: "new", launched: false,
      }), "policy")
      const complete = new Promise((resolve, reject) => { active = { resolve, reject } })
      providerWire.arm(i)
      checkpoint("turn-" + (i + 1))
      await Promise.all([request("turn/start", {
        threadId: thread, input: [{ type: "text", text: expected.text }],
        model: choice.model, effort: choice.effort,
      }), complete])
      check(!failed, "turn failed")
      seen.add(active.id)
      providerWire.verify(i + 1)
      active = undefined
    }
    done = true
  }
  return { run, receive, fail, verify: () => check(done && !failed, "unfinished") }
}

function allowedItem(item) {
  return ["userMessage", "agentMessage", "reasoning"].includes(item?.type)
}

export async function bounded(work, cleanup, timeout = 45000) {
  let timer
  try {
    await Promise.race([work(), new Promise((_, reject) => {
      timer = setTimeout(() => reject(new Error("deadline")), timeout)
    })])
  } finally {
    clearTimeout(timer)
    await cleanup()
  }
}

const preagentSha = "ba7d6f6dc2902aaac980b365b7bd9eaee6f7baa2a0dc3568d214c40343ba3bbb"
const codexSha = "5e71d014a798f154f0bf569f7b3b580b6506ddc3981fadbe8c7947c9bb8ea008"
function verifyFile(path, expected) {
  check(createHash("sha256").update(readFileSync(path)).digest("hex") === expected, "artifact")
}

function prepare(root) {
  const preagent = join(root, "preagent")
  const archive = join(root, "codex.tar.gz")
  const codex = join(root, "codex")
  verifyFile(preagent, preagentSha)
  verifyFile(archive, codexSha)
  const member = "codex-x86_64-unknown-linux-musl"
  const tar = args => execFileSync("/usr/bin/tar", args, {
    timeout: 15000, maxBuffer: 512 * 1024 * 1024, env: { PATH: "/usr/bin:/bin" },
  })
  check(tar(["-tzf", archive]).toString() === member + "\n", "archive layout")
  const bytes = tar(["-xOzf", archive, "--", member])
  check(bytes.subarray(0, 4).equals(Buffer.from([127, 69, 76, 70])), "ELF")
  writeFileSync(codex, bytes, { flag: "wx", mode: 0o700 })
  const cwd = join(root, "workspace"), home = join(root, "home"), config = join(home, ".codex")
  const tmp = join(root, "tmp"), policyPath = join(root, "policy.txt")
  for (const dir of [cwd, home, config, tmp]) mkdirSync(dir, { mode: 0o700 })
  writeFileSync(policyPath, policy, { flag: "wx", mode: 0o400 })
  const env = { HOME: home, CODEX_HOME: config, TMPDIR: tmp, LANG: "C.UTF-8", PATH: "/usr/bin:/bin" }
  return { preagent, codex, cwd, config, policyPath, env }
}

function configuration(port) {
  return [
    'model = "gpt-6.2-sol"', 'model_provider = "mock_provider"',
    'approval_policy = "never"', 'sandbox_mode = "read-only"', 'web_search = "disabled"',
    '[model_providers.mock_provider]', 'name = "Loopback fixture"',
    'base_url = "http://127.0.0.1:' + port + '/v1"', 'wire_api = "responses"',
    'requires_openai_auth = false', 'supports_websockets = false',
    'request_max_retries = 0', 'stream_max_retries = 0', "",
  ].join("\n")
}

async function proof() {
  checkpoint("isolation-gate")
  gate()
  checkpoint("verify-and-extract-inputs")
  const root = realpathSync(process.cwd())
  check(root === process.env.HOME && root === realpathSync(fileURLToPath(new URL(".", import.meta.url))),
    "lab")
  const { preagent, codex, cwd, config, policyPath, env } = prepare(root)
  const mock = wire()
  let child, closed, stopped = false, fatal, client, rejected = false
  const failure = new Promise((_, reject) => { fatal = reject })
  const fail = error => {
    rejected = true
    const reason = labels.has(error) ? error : diagnostic("transport")
    client?.fail(reason)
    fatal(reason)
  }
  const server = createServer({ maxHeaderSize: 16384, requestTimeout: 5000 }, async (req, res) => {
    try {
      check(req.socket.remoteAddress === "127.0.0.1" && req.headers.host ===
        "127.0.0.1:" + server.address().port && !req.headers["content-encoding"], "endpoint")
      const chunks = []
      let size = 0
      for await (const chunk of req) {
        size += chunk.length
        check(size <= 1024 * 1024, "request size")
        chunks.push(chunk)
      }
      const sse = mock.accept(req.method, req.url, req.headers, decode(Buffer.concat(chunks)))
      res.writeHead(200, { "content-type": "text/event-stream", connection: "close" })
      res.end(sse)
    } catch {
      res.destroy()
      fail()
    }
  })
  server.on("clientError", (_, socket) => { socket.destroy(); fail() })
  server.on("error", fail)
  const run = async () => {
    checkpoint("dummy-listener")
    await new Promise(resolve => server.listen(0, "127.0.0.1", resolve))
    writeFileSync(join(config, "config.toml"), configuration(server.address().port),
      { flag: "wx", mode: 0o400 })
    checkpoint("native-server-startup")
    child = spawn(codex, ["app-server", "--listen", "stdio://"], {
      cwd, env, shell: false, stdio: ["pipe", "pipe", "pipe"],
    })
    closed = new Promise(resolve => child.once("close", code => {
      if (!stopped || code !== 0) fail()
      resolve(code)
    }))
    child.on("error", fail)
    child.stdin.on("error", fail)
    child.stdout.on("error", fail)
    child.stderr.on("error", fail)
    let stderr = 0
    child.stderr.on("data", chunk => { if ((stderr += chunk.length) > 65536) fail() })
    client = rpc(msg => {
      check(["initialize", "initialized", "model/list"].includes(msg.method), "startup-only RPC")
      const line = JSON.stringify(msg) + "\n"
      check(Buffer.byteLength(line) <= 8192 && child.stdin.write(line), "stdio write")
    })
    const feed = frames(client.receive)
    child.stdout.on("data", chunk => { try { feed(chunk) } catch (error) { fail(error) } })
    child.stdout.on("end", () => { try { feed.end() } catch (error) { fail(error) } })
    await client.run(cwd, () => { throw diagnostic("unexpected-selection") }, mock, true)
    checkpoint("clean-shutdown")
    stopped = true
    child.stdin.end()
    check(await closed === 0, "host shutdown")
    client.verify()
    mock.verify(0)
  }
  await bounded(() => Promise.race([failure, run()]), async () => {
    if (!stopped) client?.fail()
    if (child && child.exitCode == null && child.signalCode == null) child.kill("SIGKILL")
    const drained = new Promise(resolve => server.close(resolve))
    server.closeAllConnections()
    if (closed) await closed
    await drained
  })
  check(!rejected, "late failure")
  console.log("PASS startup-only, zero thread starts, zero prompts, zero provider requests")
}

if (process.argv[1] && fileURLToPath(import.meta.url) === process.argv[1]) {
  proof().catch(error => { console.error(safeFailure(error)); process.exitCode = 1 })
}
