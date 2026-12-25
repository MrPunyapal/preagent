// OpenCode 2.4.1, isolated Linux namespace only. Importing this module starts nothing.
import { createHash, randomUUID } from "node:crypto"
import { spawn, execFileSync } from "node:child_process"
import { createServer, request } from "node:http"
import { once } from "node:events"
import { mkdir, readFile, writeFile, copyFile, realpath, lstat, readdir, appendFile } from "node:fs/promises"
import { join, resolve, dirname } from "node:path"
import { fileURLToPath } from "node:url"
import { isDeepStrictEqual } from "node:util"
import { setTimeout as sleep } from "node:timers/promises"

const lab = dirname(fileURLToPath(import.meta.url))
const prefix = "preagent-session-proof"
const hashes = {
  "opencode-linux-x64.tar.gz": "9ddd18e3faf64eaeccf6a0fcbc96a5c7a14520ae5fd5b61e5be51d894f478b47",
  "preagent": process.env.PREAGENT_PROOF_SHA256,
  "session.mjs": "c889e83ef0fa8f3beeaeb0daeeae67a495f8484f1e85491c5238a331326b5ffc",
}
const sha = bytes => createHash("sha256").update(bytes).digest("hex")
let stage = "preflight"
const checkpoint = label => { stage = label; console.log("CHECKPOINT " + label) }
const requireProof = ok => { if (!ok) throw new Error("trial check failed") }
const safeFailure = error => {
  const frames = [...String(error?.stack ?? "").matchAll(/trial\.mjs:(\d+):(\d+)/g)].slice(0, 3).map(m => m[1] + ":" + m[2])
  const name = ["Error", "TypeError", "SyntaxError", "RangeError", "AbortError"].includes(error?.name) ? error.name : "other"
  return "FAIL stage=" + stage + " type=" + name + (frames.length ? " frames=" + frames.join(",") : "")
}
const anchor = { providerID: "dummy", id: "base", variant: "medium" }
const allowed = { simple: "dummy/fast#low", standard: "dummy/base#medium", complex: "dummy/strong#high" }
const policyText = "agent=opencode\n" + Object.entries(allowed).map(([tier, model]) => tier + "_model=" + model + "\n").join("")
const permissions = [{ action: "*", resource: "*", effect: "deny" }]
const prompts = [
  { text: "  Fix a README typo\r\n", model: "fast", variant: "low" },
  { text: "Fix authentication regression\n保留 \"quotes\" & $x", model: "strong", variant: "high" },
]
const cases = ["two-turns", "changed-policy", "bad-variant", "queued", "reload"]
const dummyKey = "dummy-loopback-only"

export function configFor(paths, sessionID, origin, scenario) {
  requireProof(/^http:\/\/127\.0\.0\.1:[1-9]\d{0,4}$/.test(origin))
  const models = {}
  for (const [id, variant] of [["fast", "low"], ["base", "medium"], ["strong", "high"]]) {
    models[id] = {
      name: id, modelID: id, type: "chat",
      capabilities: { tools: true, input: ["text"], output: ["text"] },
      limit: { context: 65536, output: 4096 },
      variants: [{ id: scenario === "bad-variant" && id === "fast" ? "other" : variant,
        headers: { "x-variant": variant }, body: { reasoning: { effort: variant } } }],
    }
  }
  return {
    update: "disable", share: "disabled", automations: false, snapshots: false,
    warming: false, lsp: false, formatter: false, permissions,
    policies: [
      { action: "provider.use", resource: "*", effect: "deny" },
      { action: "provider.use", resource: "dummy", effect: "allow" },
      ...["tool.use", "mcp.use", "skill.use", "websearch.use", "integration.connect"].map(
        action => ({ action, resource: "*", effect: "deny" })),
    ],
    model: allowed.standard, default_agent: "build",
    providers: { dummy: { name: "Loopback", package: "@opencode/ai/providers/openai/responses",
      settings: { baseURL: origin, apiKey: dummyKey, transport: "http" }, models } },
    plugins: [{ package: paths.plugin, options: {
      enabled: true, sessionID, agent: "build", allowed, anchor: allowed.standard,
      executable: paths.preagent, executableSHA256: hashes.preagent,
      policy: paths.policy, policySHA256: sha(policyText),
    } }],
  }
}

export function verifyIsolation(facts) {
  const { host, current, links, routes, uid, capabilities, noNewPrivs } = facts
  requireProof(/^net:\[\d+\]$/.test(host) && /^net:\[\d+\]$/.test(current) && current !== host)
  requireProof(Number.isInteger(uid) && uid > 0 && capabilities === true && noNewPrivs === true)
  requireProof(links.length === 1 && links[0].ifname === "lo" && links[0].flags.includes("UP") &&
    links[0].flags.includes("LOOPBACK") && routes.every(r => r.dev === "lo" && r.dst !== "default" &&
      !r.gateway && !r.nexthops))
}

function gate() {
  requireProof(process.platform === "linux" && process.arch === "x64" && process.argv.length === 3 &&
    process.argv[2] === "--approved-isolated-namespace" && process.env.PREAGENT_PROOF_APPROVED === "offline-netns")
  const run = (binary, args) => execFileSync(binary, args, {
    env: { PATH: "/usr/bin:/bin" }, encoding: "utf8", timeout: 3000, maxBuffer: 65536,
  }).trim()
  const ip = (...args) => JSON.parse(run("/usr/sbin/ip", ["-j", ...args]))
  const status = run("/usr/bin/cat", ["/proc/self/status"])
  verifyIsolation({
    host: process.env.PREAGENT_HOST_NETNS, current: run("/usr/bin/readlink", ["/proc/self/ns/net"]),
    links: ip("link", "show"), routes: [...ip("-4", "route", "show", "table", "all"),
      ...ip("-6", "route", "show", "table", "all")],
    uid: process.getuid(), noNewPrivs: /^NoNewPrivs:\s+1$/m.test(status),
    capabilities: ["Inh", "Prm", "Eff", "Bnd", "Amb"].every(k => new RegExp("^Cap" + k + ":\\s+0+$", "m").test(status)),
  })
}

export function inspectRequest(method, path, headers, body, expected, previous) {
  requireProof(method === "POST" && path === "/responses" && headers.authorization === "Bearer " + dummyKey)
  requireProof(expected && body.model === expected.model && headers["x-variant"] === expected.variant &&
    body.reasoning?.effort === expected.variant && body.stream === true && Array.isArray(body.input))
  const users = body.input.filter(item => item.role === "user")
  const texts = users.map(item => {
    if (typeof item.content === "string") return item.content
    requireProof(Array.isArray(item.content) && item.content.length === 1 && item.content[0].type === "input_text")
    return item.content[0].text
  })
  requireProof(isDeepStrictEqual(texts, [...previous, expected.text]))
  return 'data: {"type":"response.completed","response":{"id":"resp_proof","status":"completed","output":[]}}\n\n'
}

async function bounded(stream, limit) {
  const parts = []
  let size = 0
  for await (const chunk of stream) {
    size += chunk.length
    requireProof(size <= limit)
    parts.push(chunk)
  }
  return Buffer.concat(parts).toString("utf8")
}

async function fakeProvider() {
  let expected
  const previous = []
  let invalid = false
  let calls = 0
  const server = createServer(async (req, res) => {
    try {
      const wanted = expected
      expected = undefined
      const response = inspectRequest(req.method, req.url, req.headers,
        JSON.parse(await bounded(req, 1024 * 1024)), wanted, previous)
      previous.push(wanted.text)
      calls++
      res.writeHead(200, { "Content-Type": "text/event-stream" })
      res.end(response)
    } catch {
      invalid = true
      res.writeHead(400).end()
    }
  })
  server.on("upgrade", (_, socket) => { invalid = true; socket.destroy() })
  server.on("clientError", (_, socket) => { invalid = true; socket.destroy() })
  server.requestTimeout = 5000
  server.listen(0, "127.0.0.1")
  await once(server, "listening")
  return {
    origin: "http://127.0.0.1:" + server.address().port,
    expect: item => { requireProof(!invalid && !expected); expected = item },
    check: count => requireProof(!invalid && !expected && calls === count),
    close: () => { server.close(); server.closeAllConnections() },
  }
}

function apiFor(url, password) {
  requireProof(/^http:\/\/127\.0\.0\.1:[1-9]\d{0,4}\/?$/.test(url))
  return async (method, path, payload, allowedStatus = [200], signal = AbortSignal.timeout(12000)) => {
    const body = payload === undefined ? undefined : JSON.stringify(payload)
    const req = request(new URL(path, url), { method, agent: false, signal,
      headers: { authorization: "Basic " + Buffer.from("opencode:" + password).toString("base64"),
        "content-type": "application/json" } })
    const response = once(req, "response")
    req.end(body)
    const [res] = await response
    const raw = await bounded(res, 1024 * 1024)
    if (!allowedStatus.includes(res.statusCode)) console.error("HTTP status=" + res.statusCode)
    requireProof(allowedStatus.includes(res.statusCode))
    return { status: res.statusCode, value: res.statusCode === 200 ? JSON.parse(raw) : undefined }
  }
}

async function inventory(api, work, name, signal) {
  const path = "/api/" + name + "?location[directory]=" + encodeURIComponent(work)
  const { value } = await api("GET", path, undefined, [200], signal)
  requireProof(value?.location?.directory === work && Array.isArray(value.data))
  return value.data
}

export async function waitForPlugin(api, work, plugin, now = () => performance.now(), pause = sleep) {
  const deadline = now() + 5000
  const signal = AbortSignal.timeout(5000)
  while (now() < deadline && !signal.aborted) {
    const plugins = await inventory(api, work, "plugin", signal)
    requireProof(now() < deadline && !signal.aborted)
    const matches = plugins.filter(p => p.id === prefix ||
      (p.source?.type === "local" && p.source.path === plugin))
    if (matches.length) {
      requireProof(matches.length === 1 && matches[0].id === prefix &&
        matches[0].source?.type === "local" && matches[0].source.path === plugin &&
        matches[0].state?.status === "active")
      return
    }
    await pause(Math.min(25, Math.max(0, deadline - now())))
  }
  throw new Error("plugin readiness deadline")
}

export async function exercise({ api, provider, sessionID, scenario, work, plugin, tamper, restart, refusal }) {
  const route = "/api/session/" + sessionID
  const session = async () => (await api("GET", route)).value.data
  const checkSession = info => requireProof(info.id === sessionID && !info.parentID && !info.fork &&
    info.agent === "build" && isDeepStrictEqual(info.model, anchor) && isDeepStrictEqual(info.permissions, permissions))
  const verifyHost = async () => {
    checkpoint("verify-plugins")
    await waitForPlugin(api, work, plugin)
    checkpoint("verify-providers")
    const providers = await inventory(api, work, "provider")
    requireProof(providers.length === 1 && providers[0].id === "dummy" &&
      providers[0].settings?.baseURL === provider.origin &&
      providers[0].package === "@opencode/ai/providers/openai/responses")
    checkpoint("verify-models")
    const models = await inventory(api, work, "model")
    requireProof(models.length === 3 && models.every(m => m.providerID === "dummy" && m.enabled &&
      m.variants.some(v => v.headers?.["x-variant"])))
    requireProof(isDeepStrictEqual(models.map(m => m.id).sort(), ["base", "fast", "strong"]))
    provider.check(0)
  }
  await verifyHost()
  checkpoint("create-session")
  const created = (await api("POST", "/api/session", {
    id: sessionID, title: "Isolated routing proof", agent: "build", model: anchor, location: { directory: work }, permissions,
  })).value.data
  checkSession(created)
  const wait = async () => {
    await api("POST", "/api/experimental/session/" + sessionID + "/wait", undefined, [204])
    requireProof(!Object.hasOwn((await api("GET", "/api/session/active")).value.data, sessionID))
    const info = await session()
    checkSession(info)
    return info
  }
  const send = async (input, status) => api("POST", route + "/prompt", input, status)
  if (scenario === "two-turns") {
    const ids = []
    for (const item of prompts) {
      const id = "msg_" + randomUUID()
      ids.push(id)
      checkpoint("admit-positive-turn-" + ids.length)
      provider.expect(item)
      const admitted = await send({ id, text: item.text, delivery: "steer", resume: true })
      requireProof(admitted.value.data.id === id)
      checkpoint("await-positive-turn-" + ids.length)
      requireProof((await wait()).outcome === "succeeded")
      checkpoint("inspect-positive-provider-" + ids.length)
      provider.check(ids.length)
      checkpoint("inspect-stored-context-" + ids.length)
      const messages = (await api("GET", route + "/context")).value.data
      const users = messages.filter(m => m.type === "user")
      requireProof(users.length === ids.length && users.every((m, i) =>
        m.id === ids[i] && m.text === prompts[i].text && m.metadata?.["preagent.route.v1"]?.messageID === m.id))
      const assistants = messages.filter(m => m.type === "assistant")
      requireProof(assistants.length === ids.length && assistants.every((m, i) =>
        isDeepStrictEqual(m.model, { providerID: "dummy", id: prompts[i].model, variant: prompts[i].variant })))
    }
    return 2
  }
  const input = { id: "msg_" + randomUUID(), text: prompts[0].text, delivery: "steer", resume: true }
  if (scenario === "changed-policy") await tamper()
  if (scenario === "queued") input.delivery = "queue"
  if (scenario === "reload") {
    await send({ ...input, resume: false })
    const inbox = (await api("GET", route + "/inbox")).value.data
    requireProof(inbox.length === 1 && inbox[0].id === input.id && inbox[0].payload.metadata?.["preagent.route.v1"])
    provider.check(0)
    api = await restart()
    await verifyHost()
    checkSession(await session())
  }
  checkpoint("negative-control-" + scenario)
  const result = await send(input, [200, 500])
  const info = await wait()
  requireProof(scenario === "queued" ? result.status === 500 : result.status === 200 && info.outcome === "failed")
  requireProof(await refusal() === (scenario === "queued" ? "prompt" : "experimental.model.resolve"))
  provider.check(0)
  return 0
}

function hostEnvironment(root, file, password) {
  const home = join(root, "home")
  return {
    PATH: "/usr/bin:/bin", HOME: home, TMPDIR: join(root, "tmp"),
    XDG_CONFIG_HOME: join(root, "config"), XDG_DATA_HOME: join(root, "data"),
    XDG_CACHE_HOME: join(root, "cache"), XDG_STATE_HOME: join(root, "state"),
    OPENCODE_CONFIG: file, OPENCODE_CONFIG_DIR: join(root, "config"),
    OPENCODE_PASSWORD: password, OPENCODE_DISABLE_MODELS_FETCH: "1",
    OPENCODE_DISABLE_PROJECT_CONFIG: "1", OPENCODE_DISABLE_CLAUDE_CODE: "1",
    OPENCODE_DISABLE_FILEWATCHER: "1", OPENCODE_DISABLE_FFF: "1",
  }
}

async function startHost(paths, password) {
  checkpoint("verify-isolation-before-host")
  gate()
  checkpoint("native-server-startup")
  const child = spawn(paths.opencode, ["serve", "--stdio", "--hostname", "127.0.0.1", "--port", "0"], {
    cwd: paths.work, env: hostEnvironment(paths.root, paths.file, password), windowsHide: true,
    shell: false, stdio: ["pipe", "pipe", "pipe"],
  })
  const ended = new Promise(done => child.once("close", done))
  let stopped = false
  const stop = async () => {
    if (stopped) return
    stopped = true
    child.stdin.end()
    const timer = setTimeout(() => child.kill("SIGKILL"), 3000)
    try { await ended } finally { clearTimeout(timer) }
  }
  try {
    const url = await new Promise((done, fail) => {
      let greeting = ""
      const timer = setTimeout(() => fail(new Error("startup timeout")), 15000)
      const reject = () => { clearTimeout(timer); fail(new Error("host startup failed")) }
      child.on("error", reject)
      child.stdin.on("error", reject)
      child.once("exit", reject)
      const classes = new Set()
      let stderrBytes = 0
      child.stderr.on("data", chunk => {
        stderrBytes += chunk.length
        if (stderrBytes > 65536) return
        const raw = chunk.toString("utf8")
        for (const [label, regexp] of [
          ["config", /config|validation|schema/i], ["plugin", /plugin|module|package/i],
          ["network", /network|connect|address|port/i], ["database", /database|sqlite/i],
          ["permission", /permission|denied/i], ["argument", /argument|unknown option|usage/i],
        ]) if (regexp.test(raw)) classes.add(label)
      })
      child.once("close", (code, signal) => {
        console.error("HOST exit=" + (Number.isInteger(code) ? code : "signal") + " stderr-bytes=" + stderrBytes + " categories=" + [...classes].sort().join(","))
      })
      child.stdout.on("data", chunk => {
        if (greeting === undefined) return
        greeting += chunk.toString("utf8")
        if (greeting.length > 4096) return reject()
        if (!greeting.includes("\n")) return
        try {
          const result = JSON.parse(greeting.split("\n")[0])
          greeting = undefined
          clearTimeout(timer)
          done(result.url)
        } catch { reject() }
      })
    })
    return { api: apiFor(url, password), stop }
  } catch (error) {
    await stop()
    throw error
  }
}

async function trial(scenario) {
  checkpoint("prepare-" + scenario)
  const root = join(lab, "run-" + randomUUID())
  const paths = {
    root, work: join(root, "work"), file: join(root, "proof.json"),
    plugin: join(root, "plugin"), policy: join(root, "policy.txt"),
    opencode: join(lab, "opencode"), preagent: join(lab, "bin", "preagent"),
  }
  await mkdir(root)
  for (const name of ["work", "plugin", "home", "config", "cache", "data", "state", "tmp",
    "appdata", "localappdata", "programdata"]) await mkdir(join(root, name))
  await copyFile(join(lab, "bin", "session.mjs"), join(paths.plugin, "session.mjs"))
  // The wrapper only records a fixed hook name on an actual adapter refusal.
  const marker = join(root, "refusal")
  const entry = [
    'import plugin from "./session.mjs"',
    'import { writeFileSync } from "node:fs"',
    'export default { id: plugin.id, setup: host => plugin.setup({ ...host, session: { ...host.session,',
    '  hook: (name, fn) => host.session.hook(name, async event => {',
    '    try { await fn(event) } catch (error) {',
    '      if (error.message === "Preagent routing refused")',
    '        writeFileSync(' + JSON.stringify(marker) + ', name, { flag: "wx" })',
    '      throw error',
    '    }',
    '  })',
    '} }) }',
  ].join("\n")
  await writeFile(join(paths.plugin, "entry.mjs"), entry, { flag: "wx" })
  await writeFile(join(paths.plugin, "package.json"), JSON.stringify({
    name: prefix, type: "module", exports: { ".": "./entry.mjs" },
  }), { flag: "wx" })
  await writeFile(paths.policy, policyText, { flag: "wx" })
  const sessionID = "ses_" + randomUUID()
  const password = randomUUID()
  checkpoint("dummy-listener-" + scenario)
  const provider = await fakeProvider()
  let host
  try {
    const config = configFor(paths, sessionID, provider.origin, scenario)
    await writeFile(paths.file, JSON.stringify(config), { flag: "wx" })
    host = await startHost(paths, password)
    const count = await exercise({ api: host.api, provider, sessionID, scenario, work: paths.work, plugin: paths.plugin,
      refusal: () => readFile(marker, "utf8"),
      tamper: () => appendFile(paths.policy, "# modified after activation\n"),
      restart: async () => {
        await host.stop()
        host = await startHost(paths, password)
        return host.api
      },
    })
    await host.stop()
    provider.check(count)
    console.log(scenario + " PASS " + count)
  } finally {
    await host?.stop()
    provider.close()
  }
}

async function main() {
  checkpoint("isolation-gate")
  gate()
  checkpoint("verify-inputs")
  requireProof(await realpath(lab) === lab)
  const bin = join(lab, "bin")
  requireProof(await realpath(bin) === bin && isDeepStrictEqual((await readdir(bin)).sort(), Object.keys(hashes).sort()))
  for (const [name, digest] of Object.entries(hashes)) {
    const file = join(bin, name)
    const info = await lstat(file)
    requireProof(info.isFile() && info.size < 512 * 1024 * 1024 && /^[a-f0-9]{64}$/.test(digest) &&
      sha(await readFile(file)) === digest)
  }
  // Extract just the verified member into a new local file inside the namespace.
  checkpoint("extract-verified-host")
  const binary = execFileSync("/usr/bin/tar", ["-xOf", join(bin, "opencode-linux-x64.tar.gz"), "opencode"],
    { env: { PATH: "/usr/bin:/bin" }, maxBuffer: 512 * 1024 * 1024, timeout: 20000 })
  requireProof(binary.subarray(0, 4).equals(Buffer.from([127, 69, 76, 70])))
  await writeFile(join(lab, "opencode"), binary, { mode: 0o700, flag: "wx" })
  for (const scenario of cases) await trial(scenario)
}

if (process.argv[1] && resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  main().catch(error => { console.error(safeFailure(error)); process.exitCode = 1 })
}
