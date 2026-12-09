// What the pills above the composer count: work that is not finished with yet. Work is finished
// with once it ended and its agent has the outcome; until then it stays on its pill.

import type { DetachedScriptSnapshot, SubagentSnapshot } from '../api/frames'

export type PillState = 'running' | 'starting' | 'asking' | 'waiting'
export type Pill = { count: number; state?: PillState }

/** Running, or ended with an outcome still to be delivered. A cancelled script delivers nothing. */
export const scriptPending = (s: DetachedScriptSnapshot) =>
    s.state === 'running' || (!s.delivered && s.state !== 'cancelled')

/** Running, asking, or ended with an outcome its agent does not have. A stop delivers nothing,
 * except one the consulted agent's deletion caused. */
export const workerPending = (w: SubagentSnapshot) =>
    w.state === 'running' ||
    w.state === 'asking' ||
    (!w.handed_over && (w.state !== 'stopped' || w.stop_reason === 'consultee_deleted'))

export function scriptPill(scripts: DetachedScriptSnapshot[]): Pill {
    const pending = scripts.filter(scriptPending)
    const running = pending.filter((s) => s.state === 'running')
    if (pending.length === 0) return { count: 0 }
    if (running.length === 0) return { count: pending.length, state: 'waiting' }
    // "Starting" until one of them has called something.
    return { count: pending.length, state: running.every((s) => s.tool_call_count === 0) ? 'starting' : 'running' }
}

export function workerPill(workers: SubagentSnapshot[]): Pill {
    const pending = workers.filter(workerPending)
    if (pending.length === 0) return { count: 0 }
    const state = pending.some((w) => w.state === 'asking')
        ? 'asking'
        : pending.some((w) => w.state === 'running')
          ? 'running'
          : 'waiting'
    return { count: pending.length, state }
}

const line = (parts: [number, string][]) =>
    parts
        .filter(([n]) => n > 0)
        .map(([n, word]) => `${n} ${word}`)
        .join(' · ')

/** "2 running · 1 to deliver". */
export function scriptsMeta(scripts: DetachedScriptSnapshot[]): string {
    const pending = scripts.filter(scriptPending)
    const running = pending.filter((s) => s.state === 'running').length
    return line([
        [running, 'running'],
        [pending.length - running, 'to deliver'],
    ])
}

/** "1 asking · 1 running · 1 to deliver". */
export function workersMeta(workers: SubagentSnapshot[]): string {
    const pending = workers.filter(workerPending)
    const asking = pending.filter((w) => w.state === 'asking').length
    const running = pending.filter((w) => w.state === 'running').length
    return line([
        [asking, 'asking'],
        [running, 'running'],
        [pending.length - asking - running, 'to deliver'],
    ])
}

/** Running first, then the rest; each in the order they were started, so a row never jumps
 * while its work goes on. */
export function listScripts(scripts: DetachedScriptSnapshot[]): DetachedScriptSnapshot[] {
    const rank = (s: DetachedScriptSnapshot) => (s.state === 'running' ? 0 : 1)
    return [...scripts].sort((a, b) => rank(a) - rank(b) || a.created_at.localeCompare(b.created_at) || a.id.localeCompare(b.id))
}

/** Asking first, then running, then the rest; each in the order hired. */
export function listWorkers(workers: SubagentSnapshot[]): SubagentSnapshot[] {
    const rank = (w: SubagentSnapshot) => (w.state === 'asking' ? 0 : w.state === 'running' ? 1 : 2)
    return [...workers].sort(
        (a, b) => rank(a) - rank(b) || a.started_at.localeCompare(b.started_at) || a.position - b.position || a.id.localeCompare(b.id)
    )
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
