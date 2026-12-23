// What the message box counts as running: work that is not finished with yet. Work is finished
// with once it ended and its agent has the outcome; until then it is counted.

import type { DetachedScriptSnapshot, SubagentSnapshot } from '../api/frames'

/** Running, or ended with an outcome still to be delivered. A cancelled script delivers nothing. */
export const scriptPending = (s: DetachedScriptSnapshot) =>
    s.state === 'running' || (!s.delivered && s.state !== 'cancelled')

/** Running, asking, or ended with an outcome its agent does not have. A stop delivers nothing,
 * except one the consulted agent's deletion caused. */
export const workerPending = (w: SubagentSnapshot) =>
    w.state === 'running' ||
    w.state === 'asking' ||
    (!w.handed_over && (w.state !== 'stopped' || w.stop_reason === 'consultee_deleted'))

export type WorkSummary = {
    count: number
    word: 'running' | 'finished'
    /** Something is moving and nothing waits for an answer. */
    live: boolean
    note?: string
}

/** The count in the message box: what runs, or, once nothing does, what is still to be delivered. */
export function workSummary(scripts: DetachedScriptSnapshot[], workers: SubagentSnapshot[]): WorkSummary | null {
    const asking = workers.filter((w) => w.state === 'asking').length
    const running = asking + workers.filter((w) => w.state === 'running').length + scripts.filter((s) => s.state === 'running').length
    if (running > 0)
        return { count: running, word: 'running', live: asking === 0, note: asking ? `${asking} waiting for an answer` : undefined }
    const finished = scripts.filter(scriptPending).length + workers.filter(workerPending).length
    return finished > 0 ? { count: finished, word: 'finished', live: false, note: 'not delivered yet' } : null
}

export type Work = { kind: 'script'; id: string; script: DetachedScriptSnapshot } | { kind: 'worker'; id: string; worker: SubagentSnapshot }

/** Scripts, subagents and consultations as one list: asking first, then running, then the rest; each
 * in the order started, so a row never jumps while its work goes on. */
export function listWork(scripts: DetachedScriptSnapshot[], workers: SubagentSnapshot[]): Work[] {
    const state = (w: Work) => (w.kind === 'script' ? w.script.state : w.worker.state)
    const started = (w: Work) => (w.kind === 'script' ? w.script.created_at : w.worker.started_at)
    const position = (w: Work) => (w.kind === 'script' ? 0 : w.worker.position)
    const rank = (w: Work) => (state(w) === 'asking' ? 0 : state(w) === 'running' ? 1 : 2)
    return [
        ...scripts.map((script): Work => ({ kind: 'script', id: script.id, script })),
        ...workers.map((worker): Work => ({ kind: 'worker', id: worker.id, worker })),
    ].sort((a, b) => rank(a) - rank(b) || started(a).localeCompare(started(b)) || position(a) - position(b) || a.id.localeCompare(b.id))
}

/** The words after a row: nothing while it simply runs, or once it is finished with. */
export type RowStatus = { text: string; failed?: boolean } | undefined

const FAILED_WORDS = { failed: 'failed', timed_out: 'timed out', interrupted: 'interrupted' } as const

export function scriptStatus(s: DetachedScriptSnapshot): RowStatus {
    if (s.state === 'failed' || s.state === 'timed_out' || s.state === 'interrupted')
        return { text: FAILED_WORDS[s.state], failed: true }
    if (s.state === 'cancelled') return { text: 'cancelled' }
    return s.state === 'succeeded' && !s.delivered ? { text: 'not delivered yet' } : undefined
}

export function workerStatus(w: SubagentSnapshot, agentName: string): RowStatus {
    if (w.state === 'asking') return { text: `waiting for ${agentName}` }
    if (w.state === 'failed' || w.state === 'timed_out') return { text: FAILED_WORDS[w.state], failed: true }
    if (w.state === 'stopped') return { text: 'stopped' }
    if (w.state === 'answered' && !w.handed_over) return { text: 'not delivered yet' }
    if (w.follow_ups) return { text: `${w.follow_ups} follow-up${w.follow_ups === 1 ? '' : 's'}` }
    return undefined
}

const HANDLE = /^[sc]_[0-9a-z]{6,}$/

/** The workers and consultations a call's arguments name: what its row can open. */
export function namedWorkers(args: Record<string, unknown> | undefined | null): string[] {
    if (!args) return []
    const named = [args.id, ...(Array.isArray(args.ids) ? args.ids : [])]
    return [...new Set(named.filter((v): v is string => typeof v === 'string' && HANDLE.test(v)))]
}
