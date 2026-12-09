import { renderToString } from 'react-dom/server'
import { describe, expect, it } from 'vitest'
import { MemoryRouter } from 'react-router'
import { ChatStatusStrip } from './ChatStatusStrip'
import type { DetachedScriptSnapshot, SessionFileRecord, SubagentSnapshot } from '../../api/frames'

const job = (state: DetachedScriptSnapshot['state'], delivered = state !== 'running'): DetachedScriptSnapshot => ({
  id: `d_${state}`,
  intent: 'run the tests',
  state,
  created_at: '2026-11-04T09:00:00Z',
  finished_at: state === 'running' ? null : '2026-11-04T09:01:00Z',
  timeout_secs: 600,
  parent_id: null,
  delivered,
  tool_call_count: 1,
})

const file: SessionFileRecord = {
  id: 'f1',
  session_slug: 'vizier-webui',
  agent_id: 'a',
  filename: 'incident-report.pdf',
  mime_type: 'application/pdf',
  size: 1024,
  file_id: 'f1',
  added_at: '2026-11-04T09:00:00Z',
}

const worker = (id: string, state: SubagentSnapshot['state'], handed_over = false): SubagentSnapshot => ({
  id,
  position: 1,
  group_size: 2,
  task: 'compare prices',
  state,
  stop_reason: null,
  question: state === 'asking' ? 'Which sheet?' : null,
  result: null,
  truncated: false,
  error: null,
  started_at: '2026-11-04T09:00:00Z',
  ended_at: null,
  topic: `w_${id}`,
  group: 'g_1',
  parent_detached_id: null,
  handed_over,
  updated_at: '2026-11-04T09:00:00Z',
})

const draw = (
  jobs: DetachedScriptSnapshot[] = [],
  files: SessionFileRecord[] = [],
  workers: SubagentSnapshot[] = [],
  aside?: { id: string; content: null; pending: boolean; onClose: () => void }
) =>
  renderToString(
    <MemoryRouter initialEntries={['/oz/chat/t1']}>
      <ChatStatusStrip
        agentId="oz"
        topicId="t1"
        scripts={jobs}
        workers={workers}
        agentName="Oz"
        files={files}
        canPromote={false}
        onFilesCleared={() => {}}
        aside={aside}
      />
    </MemoryRouter>
  )

describe("the chat's status pills", () => {
  it('draws a pill for what the agent runs and one for what it left', () => {
    const html = draw([job('running')], [file])
    expect(html).toContain('aria-label="1 Background work, running"')
    expect(html).toContain('aria-label="1 Session files"')
    expect(html).not.toContain('Subagents')
  })

  it('draws nothing when there is nothing to show', () => {
    expect(draw([job('succeeded')], [], [worker('s_1', 'answered', true)])).not.toContain('<button')
  })

  it('keeps finished work until it is delivered', () => {
    expect(draw([job('succeeded', false)])).toContain('aria-label="1 Background work, not delivered yet"')
    expect(draw([], [], [worker('s_1', 'answered')])).toContain('aria-label="1 Subagents, not delivered yet"')
  })

  it('counts workers and consultations apart, and says when one is asking', () => {
    const consultation = { ...worker('c_1', 'asking'), consultee: 'researcher' }
    const html = draw([], [], [worker('s_1', 'running'), worker('s_2', 'answered', true), consultation])
    expect(html).toContain('aria-label="1 Subagents, running"')
    expect(html).toContain('aria-label="1 Consultations, asking"')
  })

  it('gives a side question a pill of its own', () => {
    const aside = { id: 'q1', content: null, pending: true, onClose: () => {} }
    expect(draw([], [], [], aside)).toContain('aria-label="Side chat, running"')
    expect(draw([], [], [], { ...aside, pending: false })).toContain('aria-label="Side chat"')
  })
})
