// @vitest-environment happy-dom
import { MotionGlobalConfig } from 'motion/react'
import { act } from 'react'
import { createRoot, type Root } from 'react-dom/client'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import type { DetachedScriptSnapshot, SubagentSnapshot } from '../../api/frames'

vi.mock('../../api/endpoints/chat', async (original) => ({
    ...(await original<object>()),
    detachedScript: () => new Promise(() => {}),
    subagent: () => new Promise(() => {}),
    subagentHistory: () => new Promise(() => {}),
}))

import { useRunningWork } from './useRunningWork'

// Unmounting mid-animation cancels it, which happy-dom reports as an unhandled rejection.
MotionGlobalConfig.skipAnimations = true

const script = (state: DetachedScriptSnapshot['state'], delivered = false): DetachedScriptSnapshot => ({
    id: 'd_1',
    intent: 'run the tests',
    state,
    created_at: '2026-11-04T09:00:00Z',
    finished_at: null,
    timeout_secs: 600,
    parent_id: null,
    delivered,
    tool_call_count: 1,
})
const worker: SubagentSnapshot = {
    id: 's_1',
    position: 1,
    group_size: 1,
    task: 'compare prices',
    state: 'running',
    stop_reason: null,
    question: null,
    result: null,
    truncated: false,
    error: null,
    started_at: '2026-11-04T09:00:01Z',
    ended_at: null,
    topic: 'w_1',
    group: 'g_1',
    parent_detached_id: null,
    handed_over: false,
    updated_at: '2026-11-04T09:00:01Z',
}

let state: ReturnType<typeof useRunningWork>
let host: HTMLElement
let root: Root
type Options = Partial<Parameters<typeof useRunningWork>[0]>
function Host(options: Options) {
    state = useRunningWork({ agentId: 'oz', topicId: 't1', agentName: 'Oz', scripts: [], workers: [], ...options })
    return <>{state.opened?.content}</>
}
const draw = (options: Options) => act(async () => root.render(<Host {...options} />))
const go = (f: () => void) => act(async () => f())
const row = (words: string) => [...host.querySelectorAll('button')].find((b) => b.textContent?.includes(words))!

beforeEach(() => {
    ;(globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true
    host = document.body.appendChild(document.createElement('div'))
    root = createRoot(host)
})
afterEach(() => {
    act(() => root.unmount())
    host.remove()
})

describe('work behind the conversation', () => {
    it('says nothing when there is none', async () => {
        await draw({ scripts: [script('succeeded', true)] })
        expect(state).toEqual({ work: undefined, opened: null })
    })

    it('lists scripts and workers together, and a row opens its work', async () => {
        await draw({ scripts: [script('running')], workers: [worker] })
        expect(state.work).toMatchObject({ count: 2, word: 'running', open: false })
        await go(() => state.work!.onToggle())
        expect(host.textContent).toContain('run the tests')
        await go(() => row('compare prices').click())
        expect(host.textContent).not.toContain('run the tests')
        await go(() => state.opened!.onBack!())
        expect(host.textContent).toContain('run the tests')
    })

    it('keeps a row that finished while the list is open, until it closes', async () => {
        await draw({ scripts: [script('running')] })
        await go(() => state.work!.onToggle())
        await draw({ scripts: [script('succeeded', true)] })
        expect(host.textContent).toContain('run the tests')
        await go(() => state.opened!.onClose())
        expect(state).toEqual({ work: undefined, opened: null })
    })

    it('comes back to a side question once the work is closed', async () => {
        const aside = { id: 'q1', content: 'the answer', onClose: vi.fn() }
        await draw({ scripts: [script('running')], aside })
        expect(state.opened?.persistent).toBe(true)
        await go(() => state.work!.onToggle())
        expect(host.textContent).not.toContain('the answer')
        await go(() => state.opened!.onClose())
        expect(host.textContent).toContain('the answer')
        expect(aside.onClose).not.toHaveBeenCalled()
    })
})
