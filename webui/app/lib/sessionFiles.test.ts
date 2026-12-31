import { test } from 'vitest'
import assert from 'node:assert/strict'

import { drawingIn, filesByTrail } from './sessionFiles.ts'
import type { SessionFileRecord, TrailEvent, Turn } from '../api/frames.ts'

const trail = (id: string, startedAt: string) => ({ kind: 'trail' as const, events: [{ kind: 'thought' as const, id, text: '' }], startedAt })
const turn = (...blocks: ReturnType<typeof trail>[]): Turn => ({ key: blocks[0].events[0].id, blocks, live: false, clientCalls: [] }) as unknown as Turn
const file = (filename: string, added_at: string, history_uid?: string): SessionFileRecord => ({
  id: `s/${filename}`,
  session_slug: 's',
  agent_id: 'a',
  filename,
  mime_type: 'text/plain',
  size: 1,
  file_id: filename,
  added_at,
  history_uid,
})

test('a saved file goes to the last trail that had started when it was saved', () => {
  const turns = [turn(trail('t1', '2026-12-07T10:00:00Z'), trail('t2', '2026-12-07T10:00:30Z')), turn(trail('t3', '2026-12-07T10:05:00Z'))]
  const out = filesByTrail(turns, [
    file('a.csv', '2026-12-07T10:00:10Z'),
    file('b.png', '2026-12-07T10:00:40Z'),
    file('c.md', '2026-12-07T10:04:00Z'),
    file('d.zip', '2026-12-07T10:06:00Z'),
  ])
  assert.deepEqual(out.get('t1')?.map((f) => f.filename), ['a.csv'])
  assert.deepEqual(out.get('t2')?.map((f) => f.filename), ['c.md', 'b.png'])
  assert.deepEqual(out.get('t3')?.map((f) => f.filename), ['d.zip'])
})

test("a person's upload stays with their message, and older files wait for their history", () => {
  const out = filesByTrail([turn(trail('t1', '2026-12-07T10:00:00Z'))], [
    file('sent.pdf', '2026-12-07T10:00:05Z', 'req-1'),
    file('old.txt', '2026-12-07T09:00:00Z'),
  ])
  assert.equal(out.size, 0)
})

test('a file the reply hands over is left out of the strip', () => {
  const t = turn(trail('t1', '2026-12-07T10:00:00Z'))
  const attachments = [
    { filename: 'final.pdf', content: { local: '/api/v1/files/final.pdf' } },
    { filename: 'report.md', content: { artifact: { agent_id: 'a', artifact_id: 'x' } } },
    { filename: 'gone.md', content: { artifact: { agent_id: 'a', artifact_id: 'y', available: false } } },
  ]
  const handed = { ...t, outcome: { content: { Response: { attachments } } } } as unknown as Turn
  const made = ['draft.md', 'final.pdf', 'report.md', 'gone.md'].map((name, i) => file(name, `2026-12-07T10:00:0${i + 1}Z`))
  assert.deepEqual(filesByTrail([handed], made).get('t1')?.map((f) => f.filename), ['gone.md', 'draft.md'])
})

test('a later reply handing a file over does not take it from the turn that made it', () => {
  const later = turn(trail('t2', '2026-12-07T10:05:00Z'))
  const handed = { ...later, outcome: { content: { Response: { attachments: [{ filename: 'a.csv', content: { local: '/api/v1/files/a.csv' } }] } } } } as unknown as Turn
  const out = filesByTrail([turn(trail('t1', '2026-12-07T10:00:00Z')), handed], [file('a.csv', '2026-12-07T10:00:10Z')])
  assert.deepEqual(out.get('t1')?.map((f) => f.filename), ['a.csv'])
})

const script = (code: string, more = {}): TrailEvent => ({ kind: 'python', id: 'p', intent: null, code, report: null, at: '2026-12-07T10:00:00Z', ...more })
const picture = (added_at: string) => ({ ...file('a.png', added_at), mime_type: 'image/png' })

test('a running script that draws holds a place for each picture until it is saved', () => {
  const code = 'a = image_generate(prompt="x")\nb = image_generate (prompt="y")\n# image_generate(later)'
  assert.equal(drawingIn([script(code)]), 2)
  assert.equal(drawingIn([script(code)], [picture('2026-12-07T09:59:00Z'), file('n.md', '2026-12-07T10:00:05Z')]), 2)
  assert.equal(drawingIn([script(code)], [picture('2026-12-07T10:00:09Z')]), 1)
  assert.equal(drawingIn([script(code)], [picture('2026-12-07T10:00:09Z'), picture('2026-12-07T10:00:12Z'), picture('2026-12-07T10:00:15Z')]), 0)
})

test('nothing is being drawn by a script that ended, stopped, went to the background or never draws', () => {
  const code = 'image_generate(prompt="x")'
  assert.equal(drawingIn([script(code, { report: {} })]), 0)
  assert.equal(drawingIn([script(code, { stopped: true })]), 0)
  assert.equal(drawingIn([script(code, { detachedId: 'd_1' })]), 0)
  assert.equal(drawingIn([script('print("image_generate")')]), 0)
})
