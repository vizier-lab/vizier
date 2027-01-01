// Unit tests for the pure trail producers. Run with the Node test runner, which strips the
// types natively, so this needs no test framework and no new dependency:
//
//   cd webui && npx vitest run app/lib/trail.test.ts
//
// The guarantee numbers are from
// `specs/010-webui-reasoning-display/contracts/trail-model.md` §3.

import { test } from 'vitest'
import assert from 'node:assert/strict'

import {
  orderTurnsBySent,
  appendClientCall,
  appendLiveEvent,
  applyClientOutcome,
  applyClientState,
  blockDurationMs,
  groupHistory,
  latestIntent,
  liveEvent,
  onlyReacted,
  mergeEntries,
  openTurn,
  trailSummary,
  turnEvents,
} from './trail.ts'
import type { ChatMessage, TrailEvent, Turn, TurnBlock } from '../api/frames.ts'

let nextUid = 0
const entry = (content: ChatMessage['content']): ChatMessage => ({
  uid: `uid-${(nextUid += 1)}`,
  vizier_session: { agent_id: 'a', channel: 'http__someone__webui', topic: 'General' },
  content,
})

const request = (chat: string) =>
  entry({ Request: { timestamp: '2026-10-03T00:00:00Z', user: 'someone', content: { chat } } })

const response = (text: string) =>
  entry({
    Response: {
      timestamp: '2026-10-03T00:00:01Z',
      content: { message: { content: text } },
    },
  })

const think = (thought: string) =>
  entry({ ToolCall: { call_id: `c-${(nextUid += 1)}`, name: 'think', arguments: { thought } } })

const tool = (name: string, args: Record<string, unknown> = {}) =>
  entry({ ToolCall: { call_id: `c-${(nextUid += 1)}`, name, arguments: args } })

const python = (call_id: string, args: Record<string, unknown>) =>
  entry({ ToolCall: { call_id, name: 'execute_python', arguments: args } })

const toolResult = (call_id: string, content: string) => entry({ ToolResult: { call_id, content } })

const kinds = (trail: TrailEvent[]) => trail.map((e) => e.kind)

// T1 — the storage layer already ordered the entries; the grouping must not re-derive one.
test('T1 entry order in equals event order out', () => {
  const turns = groupHistory([
    request('what changed?'),
    think('check the archives'),
    tool('memory_search', { query: 'rust' }),
    python('p1', { intent: 'count the hits', code: 'len(hits)' }),
    tool('fetch', { url: 'https://example.com' }),
    response('two releases'),
  ])

  assert.equal(turns.length, 1)
  assert.deepEqual(kinds(turnEvents(turns[0])), ['thought', 'tool', 'python', 'tool'])
  assert.equal((turnEvents(turns[0])[1] as { name: string }).name, 'memory_search')
  assert.equal((turnEvents(turns[0])[3] as { name: string }).name, 'fetch')
})

// T2 — a turn with nothing on the way to its answer has an empty trail, so the renderer has
// no trail element to draw.
test('T2 an empty trail yields no trail element', () => {
  const turns = groupHistory([request('hello'), response('hi')])

  assert.equal(turns.length, 1)
  assert.deepEqual(turns[0].blocks, [])
})

// T3 — adjacent reasoning reads as one block, not as a list of fragments.
test('T3 adjacent thoughts merge', () => {
  const turns = groupHistory([
    request('why?'),
    think('first'),
    think('second'),
    tool('memory_search', { query: 'x' }),
    think('third'),
    response('because'),
  ])

  assert.deepEqual(kinds(turnEvents(turns[0])), ['thought', 'tool', 'thought'])
  assert.equal((turnEvents(turns[0])[0] as { text: string }).text, 'first\n\nsecond')
})

// ---------------------------------------------------------------------------------------------
// Mid-turn messages
// ---------------------------------------------------------------------------------------------

const say = (text: string, timestamp?: string) => ({ ...entry({ AssistantMessage: text }), timestamp })
const at = (message: ChatMessage, timestamp: string) => ({ ...message, timestamp })
const shape = (blocks: TurnBlock[]) =>
  blocks.map((b) => (b.kind === 'trail' ? kinds(b.events).join('+') : b.kind === 'message' ? `"${b.text}"` : `you: ${b.entry.content.Request?.content && 'chat' in b.entry.content.Request.content ? b.entry.content.Request.content.chat : ''}`))

test('text between two rounds is a message that splits the work', () => {
  const turns = groupHistory([
    request('go'),
    tool('memory_search'),
    say('The log points at the deploy.'),
    tool('fetch'),
    response('done'),
  ])

  assert.equal(turns.length, 1)
  assert.deepEqual(shape(turns[0].blocks), ['tool', '"The log points at the deploy."', 'tool'])
  assert.ok(turns[0].outcome)
})

test('each thing said on the way starts a new stretch of work', () => {
  const turns = groupHistory([
    request('go'),
    say('Checking first.'),
    tool('fetch'),
    say('Now the log.'),
    tool('memory_search'),
    say('Almost there.'),
    response('done'),
  ])
  assert.deepEqual(shape(turns[0].blocks), ['"Checking first."', 'tool', '"Now the log."', 'tool', '"Almost there."'])
})

test('a message keeps the time it was written', () => {
  const turns = groupHistory([request('go'), say('Checking first.', '2026-10-03T00:00:05Z'), tool('fetch'), response('done')])
  const said = turns[0].blocks[0]
  assert.equal(said.kind === 'message' && said.at, '2026-10-03T00:00:05Z')
})

test('text with no call at all is only messages', () => {
  const turns = groupHistory([request('go'), say('one'), say('two'), response('done')])
  assert.deepEqual(shape(turns[0].blocks), ['"one"', '"two"'])
})

test('an empty message makes no step', () => {
  const turns = groupHistory([request('go'), tool('fetch'), say(''), tool('fetch'), response('done')])
  assert.deepEqual(shape(turns[0].blocks), ['tool+tool'])
})

test('a report pairs with its call across the text written while it ran', () => {
  const report = { ok: true, result: 1, stdout: '', tool_calls: [], duration_ms: 3 }
  const turns = groupHistory([
    request('go'),
    python('c1', { intent: 'run', code: '1' }),
    say('A message written while the script ran.'),
    toolResult('c1', JSON.stringify(report)),
    response('done'),
  ])
  const run = turnEvents(turns[0])[0]
  assert.equal(run.kind === 'python' && run.report?.result, 1)
  assert.deepEqual(shape(turns[0].blocks), ['python', '"A message written while the script ran."'])
})

test('a stopped turn keeps its work and marks the cut-off call', () => {
  const turns = groupHistory([
    request('go'),
    tool('memory_search'),
    say('Looking further.'),
    python('c1', { intent: 'run', code: '1' }),
    toolResult('c1', 'Stopped: the person aborted the turn before this call finished.'),
    entry({ Command: 'abort' }),
  ])
  assert.equal(turns[0].aborted, true)
  assert.deepEqual(shape(turns[0].blocks), ['tool', '"Looking further."', 'python'])
  const run = turnEvents(turns[0])[1]
  assert.equal(run.kind === 'python' && run.stopped, true)
})

test('each stretch of work spans only its own steps', () => {
  const turns = groupHistory([
    request('go'),
    at(python('c1', { code: '1' }), '2026-10-03T00:00:10Z'),
    at(toolResult('c1', '{}'), '2026-10-03T00:00:14Z'),
    at(say('half way'), '2026-10-03T00:00:15Z'),
    at(tool('fetch'), '2026-10-03T00:00:20Z'),
    at(tool('fetch'), '2026-10-03T00:00:21Z'),
    response('done'),
  ])
  const trails = turns[0].blocks.filter((b) => b.kind === 'trail')
  assert.equal(trails.length, 2)
  assert.equal(trails[0].kind === 'trail' && blockDurationMs(trails[0]), 4000)
  assert.equal(trails[1].kind === 'trail' && blockDurationMs(trails[1]), 1000)
})

test('old saved history with text between rounds reads the same, with no migration', () => {
  const saved = JSON.parse(
    JSON.stringify([
      request('go'),
      entry({ AssistantMessage: 'From before the change.' }),
      entry({ ToolCall: { call_id: 'old', name: 'fetch', arguments: {} } }),
      entry({ ToolResult: { call_id: 'old', content: 'ok' } }),
      response('done'),
    ])
  ) as ChatMessage[]
  assert.deepEqual(shape(groupHistory(saved)[0].blocks), ['"From before the change."', 'tool'])
})

test('a bare newline a model sends beside each call is not a step', () => {
  const turn = groupHistory([
    request('go'),
    entry({ AssistantMessage: '\n\n' }),
    entry({ ToolCall: { call_id: 'a', name: 'fetch', arguments: {} } }),
    entry({ ToolResult: { call_id: 'a', content: 'ok' } }),
    entry({ AssistantMessage: '\n\n' }),
    entry({ ToolCall: { call_id: 'b', name: 'fetch', arguments: {} } }),
    entry({ ToolResult: { call_id: 'b', content: 'ok' } }),
    response('done'),
  ])[0]
  assert.equal(turn.blocks.length, 1)
  assert.equal(turn.blocks[0].kind === 'trail' && turn.blocks[0].events.length, 2)
})

const endedBy = (text: string, by: string | null) =>
  entry({
    Response: {
      timestamp: '2026-10-03T00:00:01Z',
      content: { message: { content: text, stats: { ended_by_tool: by } as never } },
    },
  })

test('the text a turn-ending call wrote is drawn once, as the reply', () => {
  const turns = groupHistory([
    request('draw it'),
    tool('memory_search'),
    say('Here is the page.'),
    python('c1', { code: 'ui_render()' }),
    toolResult('c1', '{}'),
    endedBy('Here is the page.', 'ui_render'),
  ])
  assert.deepEqual(shape(turns[0].blocks), ['tool+python'])
})

test('a genuine repeat in an ordinary turn is kept', () => {
  const turns = groupHistory([request('go'), say('same'), tool('fetch'), endedBy('same', null)])
  assert.deepEqual(shape(turns[0].blocks), ['"same"', 'tool'])
})

// T11 — an agent-initiated turn (a scheduled task, a dream cycle) has no request. Its trail
// belongs to a turn rather than being dropped.
test('T11 an entry with no open turn yields a turn with request undefined', () => {
  const turns = groupHistory([think('unprompted'), response('done')])

  assert.equal(turns.length, 1)
  assert.equal(turns[0].request, undefined)
  assert.deepEqual(kinds(turnEvents(turns[0])), ['thought'])
  assert.ok(turns[0].outcome)
})

// T8 — one entry kind this version does not know about must not blank the conversation.
test('T8 an unrecognised entry kind is skipped without throwing', () => {
  const unknown = entry({ SomethingNew: { whatever: true } } as unknown as ChatMessage['content'])
  const turns = groupHistory([request('hi'), unknown, think('still here'), response('hi back')])

  assert.equal(turns.length, 1)
  assert.deepEqual(kinds(turnEvents(turns[0])), ['thought'])
  assert.ok(turns[0].outcome)
})

// T7 — a turn that ends in an error still has its trail, attached to that error.
test('T7 a turn whose outcome is an error keeps its trail', () => {
  const failed = entry({
    Response: {
      timestamp: '2026-10-03T00:00:01Z',
      content: { error: { kind: 'tool_timeout', message: 'timed out' } },
    },
  })
  const turns = groupHistory([request('go'), think('trying'), failed])

  assert.deepEqual(kinds(turnEvents(turns[0])), ['thought'])
  assert.ok(turns[0].outcome?.content.Response)
})

// A python run pairs with its report by call_id, exactly, when read from history.
test('a python run takes its intent from the call and its report from the matching result', () => {
  const report = { ok: true, result: 3, stdout: '', tool_calls: [], duration_ms: 12 }
  const turns = groupHistory([
    request('compute'),
    python('call-7', { intent: 'count the samples', code: 'len(xs)' }),
    toolResult('call-7', JSON.stringify(report)),
    response('three'),
  ])

  const event = turnEvents(turns[0])[0]
  assert.equal(event.kind, 'python')
  if (event.kind !== 'python') return
  assert.equal(event.intent, 'count the samples')
  assert.equal(event.code, 'len(xs)')
  assert.deepEqual(event.report, report)
})

// T9's data half: a run recorded before `intent` existed carries none, and the model says so
// rather than inventing one.
test('a python run recorded without an intent reports intent null', () => {
  const turns = groupHistory([request('compute'), python('call-8', { code: '1 + 1' })])

  const event = turnEvents(turns[0])[0]
  assert.equal(event.kind, 'python')
  if (event.kind !== 'python') return
  assert.equal(event.intent, null)
  assert.equal(event.report, null)
})

// Rule 4: a divider belongs to no turn, and closes the one that was open.
test('checkpoint and command entries belong to no turn', () => {
  const turns = groupHistory([
    request('one'),
    think('a'),
    response('first'),
    entry({ Checkpoint: { handover: 'saved', timestamp: '2026-10-03T00:00:02Z' } }),
    entry({ Command: 'lobotomy' }),
    request('two'),
    think('b'),
    response('second'),
  ])

  assert.equal(turns.length, 2)
  assert.deepEqual(kinds(turnEvents(turns[0])), ['thought'])
  assert.deepEqual(kinds(turnEvents(turns[1])), ['thought'])
})

// T10 is structural: there is no variant for a nested call, so no producer can emit one.
test('T10 no producer emits a nested tool call', () => {
  const report = {
    ok: true,
    result: null,
    stdout: '',
    tool_calls: [{ seq: 1, name: 'memory_search', ok: true, duration_ms: 3 }],
    duration_ms: 20,
  }
  const turns = groupHistory([
    request('loop it'),
    python('call-9', { intent: 'search twelve times', code: 'for _ in range(12): search()' }),
    toolResult('call-9', JSON.stringify(report)),
  ])

  assert.deepEqual(kinds(turnEvents(turns[0])), ['python'])
})

// The live producer: same kinds, same merging, and a report paired positionally because
// `ToolChoice` carries no correlation id.
test('the live stream produces the same kinds and pairs a report positionally', () => {
  let trail: TrailEvent[] = []
  trail = appendLiveEvent(trail, { thinking: 'first' }, 'e1')
  trail = appendLiveEvent(trail, { thinking: 'second' }, 'e2')
  trail = appendLiveEvent(
    trail,
    { tool_choice: { name: 'execute_python', args: { intent: 'add', code: '1+1' } } },
    'e3'
  )
  trail = appendLiveEvent(
    trail,
    { tool_response: { response: { ok: true, result: 2, stdout: '', tool_calls: [], duration_ms: 4 } } },
    'e4'
  )
  trail = appendLiveEvent(trail, 'thinking_start', 'e5')

  assert.deepEqual(kinds(trail), ['thought', 'python'])
  assert.equal((trail[0] as { text: string }).text, 'first\n\nsecond')
  const run = trail[1]
  assert.equal(run.kind, 'python')
  if (run.kind !== 'python') return
  assert.equal(run.intent, 'add')
  assert.equal(run.report?.result, 2)
})

test('frames that are not trail events produce nothing', () => {
  for (const frame of ['thinking_start', 'empty', 'abort'] as const) {
    assert.equal(liveEvent(frame, 'id'), null)
  }
  assert.equal(liveEvent({ message: { content: 'done' } }, 'id'), null)
  assert.equal(liveEvent({ checkpoint: { handover: null } }, 'id'), null)
})

test('a reaction is no step, live or reloaded', () => {
  assert.equal(liveEvent({ tool_choice: { name: 'react_to_message', args: { emoji: '👀' } } }, 'id'), null)
  const at = '2027-01-01T10:00:00Z'
  const entry = (uid: string, content: ChatMessage['content']) => ({ uid, timestamp: at, vizier_session: {} as never, content })
  const said = (content: string) => entry('a', { Response: { timestamp: at, content: { message: { content } } } } as never)
  const before = [
    entry('q', { Request: { user: 'u', timestamp: at, content: { chat: 'thanks' } } } as never),
    entry('c', { ToolCall: { call_id: '1', name: 'react_to_message', arguments: { emoji: '👍' } } } as never),
    entry('r', { ToolResult: { call_id: '1', content: '{"status":"ok"}' } } as never),
  ]
  const [quiet, ...rest] = groupHistory([...before, said('')])
  assert.equal(rest.length, 0)
  assert.deepEqual(quiet.blocks, [])
  assert.equal(onlyReacted(quiet), true)
  assert.equal(onlyReacted(groupHistory([...before, said('ok')])[0]), false)
  assert.equal(onlyReacted(groupHistory([before[0], said('')])[0]), false)
})

// T6's data half: the label is counts, so it does not grow with the trail.
test('T6 the collapsed label is counts and a duration, not a list', () => {
  const trail: TrailEvent[] = [
    { kind: 'thought', id: '1', text: 'a' },
    { kind: 'tool', id: '2', name: 'memory_search', args: {} },
    { kind: 'tool', id: '3', name: 'fetch', args: {} },
    { kind: 'python', id: '4', intent: 'x', code: 'x', report: null },
  ]

  assert.equal(trailSummary(trail, 4200), 'Reasoning · 1 thought, 2 tools, 1 python run · 4.2s')
  assert.equal(trailSummary(trail), 'Reasoning · 1 thought, 2 tools, 1 python run')
})

// A task run's history opens with a `Request` entry carrying `unattended` content. Rendering
// it through `groupHistory` is the whole reason reusing this function was attractive, so the
// turn has to open without adopting that entry — otherwise every run's trail gains a
// nameless empty bubble and the task's instruction appears twice on screen.
const unattendedRequest = (instruction: string) =>
  entry({
    Request: {
      timestamp: '2026-10-04T09:00:00Z',
      user: 'scheduler',
      content: { unattended: instruction },
    },
  })

test('an unattended request opens a turn without becoming its request', () => {
  const thought = think('checking the merged PRs')
  const call = tool('fetch', { url: 'https://example.invalid' })
  const outcome = response('Posted to #eng. 4 PRs merged since yesterday.')

  const turns = groupHistory([
    unattendedRequest('Summarise merged PRs and post to #eng'),
    thought,
    call,
    outcome,
  ])

  assert.equal(turns.length, 1)
  assert.equal(turns[0].request, undefined)
  // The trail and the outcome are intact — the turn boundary is kept, only the request
  // bubble is not adopted.
  assert.equal(turnEvents(turns[0]).length, 2)
  assert.equal(turnEvents(turns[0])[0].kind, 'thought')
  assert.equal(turnEvents(turns[0])[1].kind, 'tool')
  assert.equal(turns[0].outcome?.uid, outcome.uid)
  assert.equal(turns[0].anchorUid, outcome.uid)
})

test('an ordinary chat request is still adopted as its turn request', () => {
  const asked = request('how are the PRs looking?')
  const turns = groupHistory([asked, response('four merged since yesterday')])

  assert.equal(turns.length, 1)
  assert.equal(turns[0].request?.uid, asked.uid)
})

// Background jobs (saved before spec 058, #82): the call that launched a job is tagged with the job id its result quotes,
// so the job tray can jump back to it.
test('a launching call in history is tagged with the job id from its result', () => {
  const turns = groupHistory([
    entry({ Request: { timestamp: 't', user: 'u', content: { chat: 'go' } } }),
    entry({ ToolCall: { call_id: 'c1', name: 'paralel_subtasks', arguments: { tasks: [] } } }),
    entry({
      ToolResult: {
        call_id: 'c1',
        content: '"Started background batch b-7f3a9c with 2 tasks. Results will arrive later."',
      },
    }),
    entry({ ToolCall: { call_id: 'c2', name: 'fetch', arguments: {} } }),
    entry({ ToolResult: { call_id: 'c2', content: 'b-000000 is not a job here' } }),
  ])

  const tools = turnEvents(turns[0]).filter((event) => event.kind === 'tool')
  assert.equal(tools.length, 2)
  assert.equal(tools[0].kind === 'tool' && tools[0].jobId, 'b-7f3a9c')
  assert.equal(tools[1].kind === 'tool' && tools[1].jobId, undefined)
})

test('background_subagents is a job launch', () => {
  const turns = groupHistory([
    entry({ Request: { timestamp: 't', user: 'u', content: { chat: 'go' } } }),
    entry({ ToolCall: { call_id: 'c1', name: 'background_subagents', arguments: { tasks: [] } } }),
    entry({
      ToolResult: {
        call_id: 'c1',
        content: '"Started background batch b-7f3a9c with 2 tasks. Results will arrive later."',
      },
    }),
  ])

  const tools = turnEvents(turns[0]).filter((event) => event.kind === 'tool')
  assert.equal(tools.length, 1)
  assert.equal(tools[0].kind === 'tool' && tools[0].jobId, 'b-7f3a9c')
})

test('the retired paralel_subtasks name is still a job launch in saved history', () => {
  const turns = groupHistory([
    entry({ Request: { timestamp: 't', user: 'u', content: { chat: 'go' } } }),
    entry({ ToolCall: { call_id: 'c1', name: 'paralel_subtasks', arguments: { tasks: [] } } }),
    entry({
      ToolResult: {
        call_id: 'c1',
        content: '"Started background batch b-7f3a9c with 2 tasks. Results will arrive later."',
      },
    }),
  ])

  const tools = turnEvents(turns[0]).filter((event) => event.kind === 'tool')
  assert.equal(tools.length, 1)
  assert.equal(tools[0].kind === 'tool' && tools[0].jobId, 'b-7f3a9c')
})

test('parallel_subagents is an ordinary tool call', () => {
  const turns = groupHistory([
    entry({ Request: { timestamp: 't', user: 'u', content: { chat: 'go' } } }),
    entry({ ToolCall: { call_id: 'c1', name: 'parallel_subagents', arguments: { tasks: [] } } }),
    entry({ ToolResult: { call_id: 'c1', content: '{"results":[]}' } }),
  ])

  const tools = turnEvents(turns[0]).filter((event) => event.kind === 'tool')
  assert.equal(tools.length, 1)
  assert.equal(tools[0].kind === 'tool' && tools[0].jobId, undefined)
})

test('a live launch result tags the most recent launching call', () => {
  let trail: TrailEvent[] = []
  trail = appendLiveEvent(
    trail,
    { tool_choice: { name: 'delegate_agent', args: { agent_id: 'b', prompt: 'x' } } },
    'e1'
  )
  trail = appendLiveEvent(
    trail,
    { tool_response: { response: "Delegated to agent 'b' as background job b-91c2e0." } },
    'e2'
  )
  assert.equal(trail.length, 1)
  assert.equal(trail[0].kind === 'tool' && trail[0].jobId, 'b-91c2e0')
})

// ---------------------------------------------------------------------------------------------
// Client tool calls
// ---------------------------------------------------------------------------------------------

const session = { agent_id: 'a', channel: 'http__someone__webui', topic: 'General' }

const clientCall = (uid: string, extra: Record<string, unknown> = {}): ChatMessage => ({
  uid,
  vizier_session: session,
  content: {
    ClientToolCall: {
      name: 'ui_render_interactive_ui',
      category: 'ui',
      tool: 'render_interactive_ui',
      arguments: { title: 'Hello', html: '<p>hi</p>' },
      ...extra,
    },
  },
})

const callFrame = (call_id: string) => ({
  call_id,
  name: 'ui_render_interactive_ui',
  category: 'ui',
  tool: 'render_interactive_ui',
  arguments: { title: 'Hello', html: '<p>hi</p>' },
  answer: true,
})

test('a client call lands in its turn, between request and outcome', () => {
  const turns = groupHistory([
    request('show me'),
    clientCall('call-1', { outcome: { status: 'ok', result: { status: 'rendered' } } }),
    python('p1', { intent: 'draw', code: 'ui_render_interactive_ui()' }),
    response('there it is'),
    request('next'),
    response('ok'),
  ])
  assert.equal(turns.length, 2)
  assert.deepEqual(turns[0].clientCalls.map((c) => c.callId), ['call-1'])
  assert.equal(turns[0].clientCalls[0].tool, 'render_interactive_ui')
  assert.equal(turns[0].clientCalls[0].outcome?.status, 'ok')
  // Not a trail event.
  assert.deepEqual(kinds(turnEvents(turns[0])), ['python'])
  assert.deepEqual(turns[1].clientCalls, [])
})

test('a turn that never finished keeps its calls', () => {
  const turns = groupHistory([request('show me'), clientCall('call-1', { outcome: { status: 'cancelled' } })])
  assert.equal(turns.length, 1)
  assert.equal(turns[0].outcome, undefined)
  assert.equal(turns[0].clientCalls[0].outcome?.status, 'cancelled')
})

test('live and reloaded turns give the same client calls', () => {
  const req = request('show me')
  let live: ChatMessage[] = [req]
  live = appendClientCall(live, callFrame('call-1'), session)
  // The display copy of the same call changes nothing.
  live = appendClientCall(live, { ...callFrame('call-1'), answer: false }, session)
  live = applyClientOutcome(live, { call_id: 'call-1', outcome: { status: 'ok', result: { ui_id: 'call-1' } } })
  live = applyClientState(live, { call_id: 'call-1', state: { n: 3 } })
  const reply = response('done')
  live = [...live, reply]

  const stored = [
    req,
    clientCall('call-1', { outcome: { status: 'ok', result: { ui_id: 'call-1' } }, state: { n: 3 } }),
    reply,
  ]
  assert.deepEqual(groupHistory(live)[0].clientCalls, groupHistory(stored)[0].clientCalls)
  assert.equal(groupHistory(live)[0].clientCalls[0].state && (groupHistory(live)[0].clientCalls[0].state as { n: number }).n, 3)
})

test('outcome and state updates apply by call id only', () => {
  const messages = [clientCall('a'), clientCall('b')]
  const next = applyClientState(messages, { call_id: 'b', state: 1 })
  assert.equal(next[0], messages[0])
  assert.equal(next[1].content.ClientToolCall?.state, 1)
  assert.equal(applyClientOutcome(messages, { call_id: 'nope', outcome: { status: 'timeout' } }), messages)
})

test('a call with no open turn opens one', () => {
  const turns = groupHistory([request('x'), response('y'), clientCall('c')])
  assert.equal(turns.length, 2)
  assert.deepEqual(turns[1].clientCalls.map((c) => c.callId), ['c'])
})

test('unknown entry kinds next to client calls still do not throw', () => {
  const odd = { ...entry({}), content: { Mystery: 1 } as unknown as ChatMessage['content'] }
  assert.doesNotThrow(() => groupHistory([request('x'), odd, clientCall('c'), response('y')]))
})

// specs/023-persist-turn-activity: the running trail is built from history, merged by uid.

const stepCall = (callId: string) =>
  entry({ ToolCall: { call_id: callId, name: 'execute_python', arguments: { intent: 'x', code: 'y' } } })
const stepResult = (callId: string) => entry({ ToolResult: { call_id: callId, content: 'done' } })

test('merging overlapping entries shows each step once, in stored order', () => {
  const a = request('go')
  const b = stepCall('c1')
  const c = stepResult('c1')
  const merged = mergeEntries([a, b], [b, c])
  assert.deepEqual(merged.map((m) => m.uid), [a.uid, b.uid, c.uid])
})

test('merging with a gap appends the new steps after the held ones', () => {
  const a = request('go')
  const b = stepCall('c1')
  const c = stepCall('c2')
  const merged = mergeEntries([a], [b, c])
  assert.deepEqual(merged.map((m) => m.uid), [a.uid, b.uid, c.uid])
})

test('an incoming entry replaces the one with the same uid', () => {
  const a = request('go')
  const replaced = { ...a, reactions: [] }
  const merged = mergeEntries([a], [replaced])
  assert.equal(merged.length, 1)
  assert.equal(merged[0], replaced)
})

test('a turn with an unanswered tool call is the open turn', () => {
  const turns = groupHistory([request('go'), stepCall('c1')])
  assert.equal(turnEvents(openTurn(turns) as Turn).length, 1)
  assert.equal(openTurn(groupHistory([request('go'), stepCall('c1'), stepResult('c1'), response('ok')])), undefined)
})

test('an aborted turn has no outcome and is marked aborted, not open', () => {
  const turns = groupHistory([request('go'), stepCall('c1'), stepResult('c1'), entry({ Command: 'abort' })])
  assert.equal(turns[0].aborted, true)
  assert.equal(openTurn(turns), undefined)
})

test('a turn ended by a turn-ending call keeps the call and its empty reply together', () => {
  const turns = groupHistory([
    request('chart it'),
    clientCall('call-1', { outcome: { status: 'ok', result: { status: 'rendered' } } }),
    response(''),
  ])
  assert.equal(turns.length, 1)
  assert.equal(turns[0].clientCalls.length, 1)
  assert.ok(turns[0].outcome)
  assert.equal(turns[0].anchorUid, turns[0].outcome?.uid)
})

test('a detached run reads as running in the background, from history and live', () => {
  const handle = { detached: true, id: 'd_k3x9a1b2', state: 'running', timeout_secs: 600 }
  const turns = groupHistory([
    request('slow'),
    python('c-d', { intent: 'run the tests', code: 'x', detached: true }),
    toolResult('c-d', JSON.stringify(handle)),
    response('started'),
  ])
  const event = turnEvents(turns[0])[0]
  assert.equal(event.kind, 'python')
  if (event.kind === 'python') {
    assert.equal(event.detachedId, 'd_k3x9a1b2')
    assert.equal(event.report, null)
  }

  const live = appendLiveEvent(
    appendLiveEvent([], { tool_choice: { name: 'execute_python', args: { intent: 'x', code: 'y' } } }, 'l1'),
    { tool_response: { response: handle } },
    'l2',
  )
  const run = live.find((e) => e.kind === 'python')
  assert.ok(run && run.kind === 'python' && run.detachedId === 'd_k3x9a1b2')
})

// The call did not ask for the background: only its result says it went there.
test('a script Send now moved reads as running in the background, from history and live', () => {
  const moved = {
    detached: true,
    id: 'd_k3x9a1b2',
    state: 'running',
    timeout_secs: 600,
    note: 'The person sent a message to be read now, so this script was moved to the background.',
  }
  const turns = groupHistory([
    request('slow'),
    python('c-m', { intent: 'run the tests', code: 'x' }),
    toolResult('c-m', JSON.stringify(moved)),
    response('read it'),
  ])
  const event = turnEvents(turns[0])[0]
  assert.ok(event.kind === 'python' && event.detachedId === 'd_k3x9a1b2' && event.report === null)

  const live = appendLiveEvent(
    appendLiveEvent([], { tool_choice: { name: 'execute_python', args: { intent: 'x', code: 'y' } } }, 'l1'),
    { tool_response: { response: moved } },
    'l2',
  )
  const run = live.find((e) => e.kind === 'python')
  assert.ok(run && run.kind === 'python' && run.detachedId === 'd_k3x9a1b2' && run.report === null)
})

// Spec 058: a detached script's delivery is saved as a request, but mid-turn it is a step.
const delivery = (text: string) =>
  entry({ Request: { timestamp: '2026-10-03T00:00:00Z', user: 'a', content: { detached_delivery: text } } })
const DELIVERED = `[Background work finished]
d_aaaaaaaa  succeeded in 6s  — check vendor A
result: 3
d_bbbbbbbb  timed out in 10m 0s  — fetch the changelog
reason: the script's time limit (600s) was reached`

test('a mid-turn delivery is a step of its turn, which stays one turn', () => {
  const turns = groupHistory([
    request('check both'),
    python('p1', { intent: 'launch', code: '1' }),
    toolResult('p1', JSON.stringify({ detached: true, id: 'd_aaaaaaaa', state: 'running', timeout_secs: 600 })),
    delivery(DELIVERED),
    python('p2', { intent: 'compare', code: '2' }),
    toolResult('p2', JSON.stringify({ ok: true, result: 1, stdout: '', tool_calls: [], duration_ms: 3 })),
    response('done'),
  ])
  assert.equal(turns.length, 1)
  assert.equal(openTurn(turns), undefined)
  const events = turnEvents(turns[0])
  assert.deepEqual(kinds(events), ['python', 'delivery', 'delivery', 'python'])
  const first = events[1]
  assert.ok(first.kind === 'delivery')
  assert.equal(first.handle, 'd_aaaaaaaa')
  assert.equal(first.state, 'succeeded')
  assert.equal(first.took, '6s')
  assert.equal(first.intent, 'check vendor A')
  assert.equal(first.body, 'result: 3')
  const second = events[2]
  assert.ok(second.kind === 'delivery' && second.took === '10m 0s' && second.state === 'timed out')
})

// Spec 059: a worker's update rides the same delivery, after any scripts.
test('a mid-turn subagent update is a step of its turn, one per worker', () => {
  const turns = groupHistory([
    request('split it'),
    delivery(`${DELIVERED}

[Subagent update] s_k3x9a1b2 — task 2 of 3 "find the EU sheet"
state: asking
question: Which one?
reply with reply_subagent(id="s_k3x9a1b2", text=...)`),
    response('done'),
  ])
  assert.equal(turns.length, 1)
  const events = turnEvents(turns[0])
  assert.deepEqual(kinds(events), ['delivery', 'delivery', 'worker_update'])
  const update = events[2]
  assert.ok(update.kind === 'worker_update')
  assert.equal(update.handle, 's_k3x9a1b2')
  assert.equal(update.position, 2)
  assert.equal(update.state, 'asking')
  assert.equal(update.body, 'question: Which one?')
  assert.equal(events[1].kind === 'delivery' && events[1].body, "reason: the script's time limit (600s) was reached")
})

test('a delivery that wakes an idle agent starts its own turn', () => {
  const wake = delivery(DELIVERED)
  const turns = groupHistory([request('hi'), response('hello'), wake, python('p3', { intent: 'x', code: '3' }), response('noted')])
  assert.equal(turns.length, 2)
  assert.equal(turns[1].request?.uid, wake.uid)
  assert.deepEqual(kinds(turnEvents(turns[1])), ['python'])
})

test('latestIntent is the newest python run that stated one', () => {
  const py = (id: string, intent: string | null): TrailEvent => ({ kind: 'python', id, intent, code: null, report: null })
  assert.equal(latestIntent([]), null)
  assert.equal(latestIntent([{ kind: 'thought', id: 't', text: 'hm' } as TrailEvent]), null)
  assert.equal(latestIntent([py('1', 'Read the config'), py('2', 'Search memory')]), 'Search memory')
  // A later run with no intent (or only whitespace) keeps the last stated one.
  assert.equal(latestIntent([py('1', 'Read the config'), py('2', null), py('3', '  ')]), 'Read the config')
})

// ---------------------------------------------------------------------------------------------
// Messages read mid-turn (specs/062-steer-busy-turn contracts/webui.md W3)
// ---------------------------------------------------------------------------------------------

const steered = (chat: string) =>
  entry({ Request: { timestamp: '2026-10-03T00:00:00Z', user: 'someone', content: { chat }, mid_turn: true } })

test('a message read mid-turn splits the turn into two trails with one reply', () => {
  const turns = groupHistory([
    request('refactor the auth module'),
    tool('fetch'),
    steered('keep the old token format'),
    tool('memory_search'),
    response('done'),
  ])
  assert.equal(turns.length, 1, 'one turn, not two')
  assert.deepEqual(shape(turns[0].blocks), ['tool', 'you: keep the old token format', 'tool'])
  assert.ok(turns[0].outcome)
})

test('a voice message read mid-turn splits the turn like a typed one', () => {
  const recording = { filename: 'u-1.wav', content: { local: '/files/u-1' } }
  const spoken = entry({
    Request: { timestamp: '2026-10-03T00:00:00Z', user: 'someone', content: { audio_chat: [recording, 'only the last week'] }, mid_turn: true },
  })
  const turns = groupHistory([request('go'), tool('fetch'), spoken, tool('fetch'), response('done')])
  assert.equal(turns.length, 1, 'one turn, not two')
  assert.deepEqual(turns[0].blocks.map((b) => b.kind), ['trail', 'steer', 'trail'])
  const steer = turns[0].blocks[1]
  assert.ok(steer.kind === 'steer' && steer.entry === spoken, 'the recording is kept with it')
  assert.ok(turns[0].outcome)
})

test('two messages read at two boundaries make three trail parts', () => {
  const turns = groupHistory([
    request('go'),
    tool('fetch'),
    steered('one'),
    tool('fetch'),
    steered('two'),
    tool('fetch'),
    response('done'),
  ])
  assert.deepEqual(shape(turns[0].blocks), ['tool', 'you: one', 'tool', 'you: two', 'tool'])
})

test('several messages read at one boundary sit together between the same two trails', () => {
  const turns = groupHistory([request('go'), tool('fetch'), steered('one'), steered('two'), tool('fetch'), response('done')])
  assert.deepEqual(shape(turns[0].blocks), ['tool', 'you: one', 'you: two', 'tool'])
})

test('a message the turn never read opens a turn of its own', () => {
  const turns = groupHistory([request('go'), tool('fetch'), response('done'), request('second'), response('ok')])
  assert.equal(turns.length, 2)
  assert.deepEqual(shape(turns[0].blocks), ['tool'])
})

// Spec 063: a page version belongs to the reply of the turn that drew it, in order, and never to
// its trail; a fixed draft and its fix are both kept so the draft can be drawn collapsed.
test('page versions belong to the turn that drew them, in order', () => {
  const page = (version: number) => entry({ UiPage: { page_id: 'pg_1', version, title: 'Chess' } })
  const turns = groupHistory([request('a chess game'), python('c1', {}), toolResult('c1', '{}'), page(1), page(2), response('')])
  assert.equal(turns.length, 1)
  assert.deepEqual(
    turns[0].pages.map((p) => p.content.UiPage?.version),
    [1, 2]
  )
  assert.ok(turns[0].blocks.every((b) => b.kind !== 'trail' || b.events.every((e) => e.id !== turns[0].pages[0].uid)))
})

// Spec 055: the thread in the order messages were sent, each turn whole.
const sentTurn = (key: string, sent?: string): Turn =>
  ({
    key,
    request: sent
      ? ({ uid: `r-${key}`, timestamp: sent, content: { Request: { timestamp: sent, user: '', content: { chat: key } } } } as unknown as ChatMessage)
      : undefined,
    blocks: [],
    live: false,
    clientCalls: [],
    questions: [],
    pages: [],
  }) as Turn

test('orderTurnsBySent places a message stored late by when it was sent, with its whole turn', () => {
  const arrived = [sentTurn('typed', '2026-11-21T10:00:05Z'), sentTurn('spoken', '2026-11-21T10:00:02Z')]
  assert.deepEqual(orderTurnsBySent(arrived).map((t) => t.key), ['spoken', 'typed'])
})

test('orderTurnsBySent keeps a turn with no message after the one before it', () => {
  const arrived = [sentTurn('a', '2026-11-21T10:00:01Z'), sentTurn('task'), sentTurn('b', '2026-11-21T10:00:03Z')]
  assert.deepEqual(orderTurnsBySent(arrived).map((t) => t.key), ['a', 'task', 'b'])
})

test('orderTurnsBySent is stable for equal times', () => {
  const at = '2026-11-21T10:00:01Z'
  assert.deepEqual(orderTurnsBySent([sentTurn('x', at), sentTurn('y', at)]).map((t) => t.key), ['x', 'y'])
})

const reasoning = (text: string) => entry({ Reasoning: { text, provider: 'anthropic', model: 'claude-opus-5-6' } })

test('saved reasoning is a thought before the step it led to', () => {
  const [turn] = groupHistory([request('hi'), reasoning('first'), tool('fetch', { url: 'x' }), reasoning('second'), response('done')])
  assert.deepEqual(kinds(turnEvents(turn)), ['thought', 'tool', 'thought'])
})

test('a reply without tools gets a trail for its reasoning, and one stopped after it keeps it', () => {
  const [answered] = groupHistory([request('hi'), reasoning('only this'), response('done')])
  assert.deepEqual(turnEvents(answered).map((e) => e.kind === 'thought' && e.text), ['only this'])
  const [stopped] = groupHistory([request('hi'), reasoning('half way')])
  assert.deepEqual(kinds(turnEvents(stopped)), ['thought'])
})

test('blank reasoning makes no trail', () => {
  const [turn] = groupHistory([request('hi'), reasoning('  '), response('done')])
  assert.deepEqual(turnEvents(turn), [])
})
