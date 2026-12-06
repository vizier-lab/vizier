#!/usr/bin/env node
// End-to-end check of an agent app's page tools through the real topic socket
// (specs/072-agent-apps quickstart §9) against a running vizier with apps on and an agent on the
// offline `dummyplug` provider. The script's own socket is a fake tab: it declares the app's
// tools as the open page would and answers the driver's calls.
//
//   VIZIER_URL=ws://localhost:9917 VIZIER_TOKEN=<jwt> AGENT=plug node scripts/apps-e2e.mjs
//
// It makes an app of its own and removes it at the end. Dependency-free: Node ≥ 22 has a global
// WebSocket and fetch. Exits non-zero with the name of the first check that fails.

const BASE = (process.env.VIZIER_URL ?? 'ws://localhost:9999').replace(/\/$/, '')
const TOKEN = process.env.VIZIER_TOKEN
const AGENT = process.env.AGENT ?? 'plug'
const USER = process.env.VIZIER_USER ?? 'e2e'
const HTTP = BASE.replace(/^ws/, 'http')

if (!TOKEN) {
  console.error('VIZIER_TOKEN is required')
  process.exit(2)
}

let current = 'setup'
function check(name, ok, detail) {
  if (!ok) {
    console.error(`FAIL ${current} › ${name}${detail === undefined ? '' : `\n  ${typeof detail === 'string' ? detail : JSON.stringify(detail).slice(0, 2000)}`}`)
    process.exit(1)
  }
  console.log(`  ok ${name}`)
}

async function api(method, path, body) {
  const res = await fetch(`${HTTP}/api/v1${path}`, {
    method,
    headers: { authorization: `Bearer ${TOKEN}`, ...(body ? { 'content-type': 'application/json' } : {}) },
    body: body ? JSON.stringify(body) : undefined,
  })
  const answer = await res.json().catch(() => ({}))
  if (!res.ok) throw new Error(`${method} ${path} → ${res.status} ${JSON.stringify(answer)}`)
  return answer.data
}

const reply = (frame) => frame?.content?.message?.content

/** A socket on a conversation, answering each page tool call with `answer(call)`. */
function connect(agent, channel, topic, answer) {
  const url = `${BASE}/api/v1/agents/${agent}/channel/${channel}/topic/${topic}/chat?token=${TOKEN}`
  const ws = new WebSocket(url)
  const frames = []
  const calls = []
  const waiters = []
  const send = (frame) => ws.send(JSON.stringify(frame))
  ws.addEventListener('message', (event) => {
    const frame = JSON.parse(event.data)
    frames.push(frame)
    const call = frame.client_tool_call
    if (call?.answer) {
      calls.push(call)
      send({ client_tool_result: { call_id: call.call_id, ...answer(call) } })
    }
    for (const waiter of [...waiters]) {
      if (waiter.predicate(frame)) {
        waiters.splice(waiters.indexOf(waiter), 1)
        waiter.resolve(frame)
      }
    }
  })
  return {
    frames,
    calls,
    send,
    opened: new Promise((resolve, reject) => {
      ws.addEventListener('open', resolve, { once: true })
      ws.addEventListener('error', reject, { once: true })
    }),
    next(predicate, from = 0, timeoutMs = 30000) {
      const seen = frames.slice(from).find(predicate)
      if (seen) return Promise.resolve(seen)
      return new Promise((resolve, reject) => {
        const waiter = { predicate, resolve }
        waiters.push(waiter)
        setTimeout(() => reject(new Error(`${current}: no matching frame within ${timeoutMs} ms`)), timeoutMs).unref?.()
      })
    },
    close: () => ws.close(),
  }
}

const declared = (name, description) => ({ name, category: 'app', description, input_schema: { type: 'object', properties: { row: { type: 'integer' } } } })
const python = (code) => ({ chat: JSON.stringify({ tool: 'execute_python', arguments: { code, intent: 'e2e' } }) })

async function turn(socket, code, extra) {
  const from = socket.frames.length
  socket.send({ timestamp: new Date().toISOString(), user: USER, content: python(code), metadata: {}, ...extra })
  return reply(await socket.next((f) => typeof reply(f) === 'string', from))
}

const app = await api('POST', '/apps', { driver: AGENT, name: 'E2E', icon: 'list' })
const channel = `app__${app.id}`
const topic = app.conversations.last_topic
try {
  current = 'build'
  const socket = connect(AGENT, channel, topic, (call) =>
    call.tool === 'highlight' ? { ok: { highlighted: call.arguments.row ?? null } } : { error: 'unexpected tool' }
  )
  await socket.opened
  const tools = '{"upsert": [{"name": "highlight", "description": "Highlight a row.", "input_schema": {"type": "object", "properties": {"row": {"type": "integer"}}}}]}'
  const built = await turn(socket, `app_write(path="index.html", content="<p>rows</p>")
app_manifest(tools=${tools})
print(app_save())`)
  check('the first version declares a page tool', built.includes('saved'), built)

  const offered = { client_tools: [declared('highlight', 'Highlight a row.'), declared('evil_tool', 'Not in the manifest.')] }

  current = '§9 a manifest tool is answered by the page'
  const answered = await turn(socket, 'print(app_highlight(row=2))', offered)
  check('the page answered the call', answered.includes('highlighted') && socket.calls.length === 1, answered)

  current = '§9 only the manifest tools are offered'
  const evil = await turn(socket, 'print(list_tools(category="app"))', offered)
  check('an undeclared tool is not offered', evil.includes('app_highlight') && !evil.includes('evil_tool'), evil)

  current = '§9 an ordinary chat gets no app tools'
  const plain = connect(AGENT, 'vizier-webui', crypto.randomUUID(), () => ({ error: 'no' }))
  await plain.opened
  const none = await turn(plain, 'print(app_highlight(row=1))')
  check('the tool is unknown there', !none.includes('highlighted') && plain.calls.length === 0, none)
  plain.close()
  socket.close()
} finally {
  await api('DELETE', `/apps/${app.id}`)
}
console.log('done')
process.exit(0)
