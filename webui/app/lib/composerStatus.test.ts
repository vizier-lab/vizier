import { describe, expect, it } from 'vitest'
import type { DetachedScriptSnapshot, SubagentSnapshot } from '../api/frames'
import {
    listWorkers,
    namedWorkers,
    scriptPending,
    scriptPill,
    scriptStatus,
    scriptsMeta,
    workerPending,
    workerPill,
    workerStatus,
    workersMeta,
} from './composerStatus'

const script = (over: Partial<DetachedScriptSnapshot> = {}): DetachedScriptSnapshot => ({
    id: 'd_1',
    intent: 'run the tests',
    state: 'running',
    created_at: '2026-11-04T09:00:00Z',
    finished_at: null,
    timeout_secs: 600,
    parent_id: null,
    delivered: false,
    tool_call_count: 1,
    ...over,
})

const worker = (id: string, over: Partial<SubagentSnapshot> = {}): SubagentSnapshot => ({
    id,
    position: 1,
    group_size: 1,
    task: `task ${id}`,
    state: 'running',
    stop_reason: null,
    question: null,
    result: null,
    truncated: false,
    error: null,
    started_at: '2026-11-14T10:00:00Z',
    ended_at: null,
    topic: `w_${id}`,
    group: 'g_1',
    parent_detached_id: null,
    handed_over: false,
    updated_at: '2026-11-14T10:00:00Z',
    ...over,
})

describe('what stays on a pill', () => {
    it('keeps a finished script until it is delivered, and drops a cancelled one at once', () => {
        expect(scriptPending(script({ state: 'succeeded' }))).toBe(true)
        expect(scriptPending(script({ state: 'succeeded', delivered: true }))).toBe(false)
        expect(scriptPending(script({ state: 'cancelled' }))).toBe(false)
    })

    it('keeps a finished worker until its agent has the outcome', () => {
        expect(workerPending(worker('s_1', { state: 'answered' }))).toBe(true)
        expect(workerPending(worker('s_1', { state: 'answered', handed_over: true }))).toBe(false)
        expect(workerPending(worker('s_1', { state: 'asking', handed_over: true }))).toBe(true)
    })

    it('drops a stopped worker, unless its consulted agent was deleted', () => {
        expect(workerPending(worker('s_1', { state: 'stopped', stop_reason: 'by_agent' }))).toBe(false)
        expect(workerPending(worker('c_1', { state: 'stopped', stop_reason: 'consultee_deleted' }))).toBe(true)
    })
})

describe('the pills', () => {
    it('says starting until a running script has called something', () => {
        expect(scriptPill([script({ tool_call_count: 0 })])).toEqual({ count: 1, state: 'starting' })
        expect(scriptPill([script()])).toEqual({ count: 1, state: 'running' })
    })

    it('counts the undelivered with the running, and waits when only they are left', () => {
        expect(scriptPill([script(), script({ id: 'd_2', state: 'succeeded' })])).toEqual({ count: 2, state: 'running' })
        expect(scriptPill([script({ state: 'succeeded' })])).toEqual({ count: 1, state: 'waiting' })
        expect(scriptPill([script({ state: 'succeeded', delivered: true })])).toEqual({ count: 0 })
    })

    it('says asking before running', () => {
        const workers = [worker('s_1'), worker('s_2', { state: 'asking' })]
        expect(workerPill(workers)).toEqual({ count: 2, state: 'asking' })
    })
})

describe('the panels', () => {
    it('names what is left', () => {
        expect(scriptsMeta([script(), script({ id: 'd_2' }), script({ id: 'd_3', state: 'failed' })])).toBe(
            '2 running · 1 to deliver'
        )
        expect(workersMeta([worker('s_1'), worker('s_2', { state: 'asking' })])).toBe('1 asking · 1 running')
    })

    it('lists the asking first, then the running, then the rest', () => {
        const listed = listWorkers([worker('s_done', { state: 'answered' }), worker('s_run'), worker('s_ask', { state: 'asking' })])
        expect(listed.map((w) => w.id)).toEqual(['s_ask', 's_run', 's_done'])
    })

    it('words a row by what it waits on', () => {
        expect(scriptStatus(script())).toBeUndefined()
        expect(scriptStatus(script({ state: 'succeeded' }))).toEqual({ text: 'not delivered yet' })
        expect(scriptStatus(script({ state: 'timed_out' }))).toEqual({ text: 'timed out', failed: true })
        expect(workerStatus(worker('s_1', { state: 'asking' }), 'talos')).toEqual({ text: 'waiting for talos' })
        expect(workerStatus(worker('c_1', { state: 'answered', handed_over: true, follow_ups: 1 }), 'talos')).toEqual({
            text: '1 follow-up',
        })
    })
})

describe('namedWorkers', () => {
    it('reads the handles a wait or a read names', () => {
        expect(namedWorkers({ ids: ['s_k3x9a1b2', 'c_9fj2m0qa'] })).toEqual(['s_k3x9a1b2', 'c_9fj2m0qa'])
        expect(namedWorkers({ id: 's_k3x9a1b2', answer: 'eu-west' })).toEqual(['s_k3x9a1b2'])
        expect(namedWorkers({ id: 'ops/runbooks' })).toEqual([])
        expect(namedWorkers(undefined)).toEqual([])
    })
})
