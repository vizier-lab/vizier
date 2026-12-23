import { describe, expect, it } from 'vitest'
import type { DetachedScriptSnapshot, SubagentSnapshot } from '../api/frames'
import {
    listWork,
    namedWorkers,
    scriptPending,
    scriptStatus,
    workerPending,
    workerStatus,
    workSummary,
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

describe('what is still counted', () => {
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

describe('the count in the message box', () => {
    it('counts scripts and workers together while they run', () => {
        expect(workSummary([script()], [worker('s_1'), worker('c_1')])).toEqual({ count: 3, word: 'running', live: true, note: undefined })
    })

    it('stands still while one waits for an answer', () => {
        expect(workSummary([script()], [worker('s_1', { state: 'asking' })])).toEqual({
            count: 2,
            word: 'running',
            live: false,
            note: '1 waiting for an answer',
        })
    })

    it('leaves the finished out until only they are left, and says nothing once they are delivered', () => {
        const done = script({ id: 'd_2', state: 'succeeded' })
        expect(workSummary([script(), done], [])?.count).toBe(1)
        expect(workSummary([done], [])).toEqual({ count: 1, word: 'finished', live: false, note: 'not delivered yet' })
        expect(workSummary([{ ...done, delivered: true }], [])).toBeNull()
    })
})

describe('the list', () => {
    it('puts the asking first, then what runs, then the rest, whatever kind they are', () => {
        const listed = listWork(
            [script({ id: 'd_run' }), script({ id: 'd_done', state: 'succeeded' })],
            [worker('s_done', { state: 'answered' }), worker('s_run'), worker('s_ask', { state: 'asking' })]
        )
        expect(listed.map((w) => w.id)).toEqual(['s_ask', 'd_run', 's_run', 'd_done', 's_done'])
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
