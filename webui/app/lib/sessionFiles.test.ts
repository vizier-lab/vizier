import { test } from 'vitest'
import assert from 'node:assert/strict'

import { filesByTrail } from './sessionFiles.ts'
import type { SessionFileRecord, Turn } from '../api/frames.ts'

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
  assert.deepEqual(out.get('t2')?.map((f) => f.filename), ['b.png', 'c.md'])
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
  assert.deepEqual(filesByTrail([handed], made).get('t1')?.map((f) => f.filename), ['draft.md', 'gone.md'])
})

test('a later reply handing a file over does not take it from the turn that made it', () => {
  const later = turn(trail('t2', '2026-12-07T10:05:00Z'))
  const handed = { ...later, outcome: { content: { Response: { attachments: [{ filename: 'a.csv', content: { local: '/api/v1/files/a.csv' } }] } } } } as unknown as Turn
  const out = filesByTrail([turn(trail('t1', '2026-12-07T10:00:00Z')), handed], [file('a.csv', '2026-12-07T10:00:10Z')])
  assert.deepEqual(out.get('t1')?.map((f) => f.filename), ['a.csv'])
})
