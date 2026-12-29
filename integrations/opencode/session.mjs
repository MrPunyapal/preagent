// Experimental OpenCode 2.4.1 server plugin. Explicit single-session opt-in only.
import { spawn } from "node:child_process"
import { createHash, randomUUID } from "node:crypto"
import { readFile, lstat } from "node:fs/promises"
import { isAbsolute, normalize } from "node:path"
import { isDeepStrictEqual } from "node:util"

const key = "preagent.route.v1"
const sha = value => createHash("sha256").update(value).digest("hex")
const check = condition => {
  if (!condition) throw new Error("Preagent routing refused")
}

async function verify(path, digest, limit) {
  check(typeof path === "string" && isAbsolute(path) && normalize(path) === path)
  check(!path.startsWith("\\\\") && /^[a-f0-9]{64}$/.test(digest))
  const stat = await lstat(path)
  check(stat.isFile() && stat.size <= limit)
  check(sha(await readFile(path)) === digest)
}

// Only the verified dry-run binary runs. Its output and all child errors stay private.
export function preview(config, prompt, start = spawn, timeout = 2000) {
  return new Promise((resolve, reject) => {
    const child = start(config.executable, [
      "auto", "--policy", config.policy, "--json", "--dry-run", "--no-git", "--stdin",
    ], { shell: false, windowsHide: true, env: {}, stdio: ["pipe", "pipe", "pipe"] })
    let failed = false
    let bytes = 0
    const chunks = []
    const stop = () => {
      if (failed) return
      failed = true
      clearTimeout(timer)
      child.stdin.destroy()
      child.stdout.destroy()
      child.stderr.destroy()
      child.kill("SIGKILL")
      reject(new Error("Preagent preview failed"))
    }
    const timer = setTimeout(stop, timeout)
    child.on("error", stop)
    for (const stream of [child.stdin, child.stdout, child.stderr]) stream.on("error", stop)
    child.stderr.on("data", stop)
    child.stdout.on("data", chunk => {
      bytes += chunk.length
      if (bytes > 4096) stop()
      else if (!failed) chunks.push(chunk)
    })
    child.once("close", (code, signal) => {
      clearTimeout(timer)
      if (failed) return
      if (code !== 0 || signal) return reject(new Error("Preagent preview failed"))
      resolve(Buffer.concat(chunks))
    })
    child.stdin.end(prompt, "utf8")
  })
}

function ref(value) {
  check(typeof value === "string" && value.length <= 256 &&
    /^[a-zA-Z0-9][\w.-]*\/[a-zA-Z0-9][\w.:@+-]*(?:\/[a-zA-Z0-9][\w.:@+-]*)*(?:#[a-zA-Z0-9][\w.-]*)?$/.test(value))
  const [name, variant] = value.split("#")
  const slash = name.indexOf("/")
  return { providerID: name.slice(0, slash), id: name.slice(slash + 1), ...(variant ? { variant } : {}) }
}

function selection(bytes, allowed) {
  const raw = new TextDecoder("utf-8", { fatal: true }).decode(bytes).trimEnd()
  const result = JSON.parse(raw)
  const { schema, tier, uncertain, agent, model, effort, mode, launched } = result
  // Require the exact compact schema emitted by the pinned CLI, including key order.
  check(raw === JSON.stringify({ schema, tier, uncertain, agent, model, effort, mode, launched }))
  check(schema === 1 && ["simple", "standard", "complex"].includes(tier) &&
    typeof uncertain === "boolean" && !(uncertain && tier === "simple") &&
    agent === "opencode" && effort === null && mode === "new" && launched === false &&
    allowed[tier] === model)
  return ref(model)
}

function compatible(models, anchor, selected) {
  const lookup = target => {
    const matches = models.filter(m => m.id === target.id && m.providerID === target.providerID)
    check(matches.length === 1)
    const m = matches[0]
    check(m.enabled === true && m.status === "active" && (!m.type || m.type === "chat") &&
      m.capabilities?.tools === true && m.capabilities.input?.includes("text") &&
      m.capabilities.output?.includes("text") && typeof m.modelID === "string" &&
      (!target.variant || m.variants?.some(v => v.id === target.variant)))
    return m
  }
  const a = lookup(anchor)
  const b = lookup(selected)
  // OpenCode picks patch vs edit/write from the anchor before the resolver runs.
  const patch = m => [m.id, m.modelID].map(id => id.toLowerCase()).some(id => id.includes("gpt-")) &&
    [m.id, m.modelID].every(id => !/oss|gpt-4/i.test(id))
  check(patch(a) === patch(b) && isDeepStrictEqual(a.capabilities, b.capabilities) &&
    isDeepStrictEqual(a.limit, b.limit) && isDeepStrictEqual(a.compatibility, b.compatibility))
  return [a.modelID, b.modelID]
}

function plain(prompt) {
  check(typeof prompt?.text === "string" && prompt.text.trim() && !prompt.text.includes("\0") &&
    Buffer.byteLength(prompt.text) <= 1048576 && Buffer.from(prompt.text).toString() === prompt.text &&
    ["files", "agents", "skills"].every(name => prompt[name] === undefined ||
      (Array.isArray(prompt[name]) && !prompt[name].length)))
}

export async function setup(host, run = preview) {
  const config = structuredClone(host.options)
  if (config?.enabled !== true) return
  const { sessionID, agent, allowed } = config
  const anchor = ref(config.anchor)
  check(/^ses_[\w-]+$/.test(sessionID) && typeof agent === "string" && agent &&
    ["simple", "standard", "complex"].every(tier => ref(allowed[tier]).providerID === anchor.providerID))
  const files = () => Promise.all([
    verify(config.executable, config.executableSHA256, 64 * 1024 * 1024),
    verify(config.policy, config.policySHA256, 8192),
  ])
  await files()
  const nonce = randomUUID()
  let pending
  let resolving = false
  let closed = false
  const bound = async () => {
    const session = await host.session.get({ sessionID })
    check(!closed && session.id === sessionID && !session.parentID && !session.fork &&
      !session.revert && !session.time?.archived && session.agent === agent &&
      isDeepStrictEqual(session.model, anchor))
    return session
  }
  const guard = fn => async event => {
    if (event.sessionID !== sessionID) return
    try {
      check(!closed)
      await fn(event)
    } catch {
      closed = true
      pending = undefined
      throw new Error("Preagent routing refused")
    }
  }
  const hooks = []
  const dispose = async () => {
    closed = true
    pending = undefined
    await Promise.all(hooks.map(hook => hook.dispose()))
  }
  try {
    hooks.push(await host.session.hook("prompt", guard(async event => {
      check(!pending && !resolving && event.delivery === "steer" &&
        /^msg_[\w-]+$/.test(event.messageID) && !Object.hasOwn(event.metadata ?? {}, key))
      plain(event.prompt)
      const marker = { nonce, sessionID, messageID: event.messageID }
      // Only opaque identifiers persist in native metadata. Keep the digest in memory.
      pending = { marker, digest: sha(event.prompt.text) }
      const session = await bound()
      check(session.time && (session.time.busy === undefined ||
        (Number.isFinite(session.time.busy) && Number.isFinite(session.time.idle) &&
          session.time.idle >= session.time.busy)))
      event.metadata = { ...event.metadata, [key]: { ...marker } }
    })))
    hooks.push(await host.session.hook("experimental.model.resolve", guard(async event => {
      if (event.kind !== "primary") return
      check(!resolving && pending && event.agent === agent && isDeepStrictEqual(event.model, anchor))
      resolving = true
      const current = pending
      const delivered = async () => {
        await bound()
        const messages = await host.session.context({ sessionID })
        // The user can change the session selection while context is being read.
        await bound()
        const last = messages.at(-1)
        check(!closed && pending === current && last?.type === "user" &&
          last.id === current.marker.messageID && isDeepStrictEqual(last.metadata?.[key], current.marker) &&
          sha(last.text) === current.digest)
        plain(last)
        return last.text
      }
      const prompt = await delivered()
      await files()
      const selected = selection(await run(config, prompt), allowed)
      const catalog = await host.model.list({ types: ["chat"] })
      const modelIDs = compatible(catalog.data, anchor, selected)
      check(await delivered() === prompt && !closed && pending === current)
      // A stable OpenCode reference can alias a different catalog model on a later step.
      check(!current.selected || (isDeepStrictEqual(current.selected, selected) &&
        isDeepStrictEqual(current.modelIDs, modelIDs)))
      current.modelIDs = modelIDs
      current.selected = selected
      event.model = { ...selected }
      resolving = false
    })))
    hooks.push(await host.session.hook("context", guard(async event => {
      await bound()
      const last = event.messages.at(-1)
      check(pending?.selected && event.agent === agent && isDeepStrictEqual(event.model, pending.selected) &&
        last?.role === "user" && last.id === pending.marker.messageID &&
        isDeepStrictEqual(last.metadata?.[key], pending.marker) &&
        Array.isArray(last.content) && last.content.length === 1 &&
        last.content[0]?.type === "text" && sha(last.content[0].text) === pending.digest)
    })))
    hooks.push(await host.session.hook("experimental.idle", guard(event => {
      check(!resolving && pending?.selected && event.background.length === 0)
      pending = undefined
    })))
  } catch {
    await dispose()
    throw new Error("Preagent setup refused")
  }
  return dispose
}

export default { id: "preagent-session-proof", setup: host => setup(host) }
