import type { SubagentSnapshot, SubagentState, SubagentStopReason } from '../api/frames'

/** "m:ss" from hire to the end, or to `now` while unfinished. */
export function workerElapsed(w: Pick<SubagentSnapshot, 'started_at' | 'ended_at'>, now: number): string {
    const end = w.ended_at ? Date.parse(w.ended_at) : now
    const s = Math.max(0, Math.round((end - Date.parse(w.started_at)) / 1000))
    return `${Math.floor(s / 60)}:${String(s % 60).padStart(2, '0')}`
}

/** A consultation of another agent, not a temporary worker. */
export const isConsultation = (w: Pick<SubagentSnapshot, 'consultee'>) => !!w.consultee

/** Why a stopped worker or consultation stopped, for its line. */
export function stopReasonText(reason: SubagentStopReason | null, agentName: string): string | undefined {
    if (!reason) return undefined
    if (reason === 'by_agent') return `by ${agentName}`
    if (reason === 'consultee_deleted') return 'the consulted agent was deleted'
    return reason === 'conversation_deleted' ? 'the conversation was deleted' : 'the agent was deleted'
}

/** One worker or consultation outcome a delivery carries (`render_update`'s format). */
export type WorkerUpdate = {
    handle: string
    /** A consultation's consulted agent. */
    agent?: string
    position: number
    size: number
    title: string
    state: string
    /** The question, result or error lines, without the instruction addressed to the agent. */
    body: string
}

const UPDATE_HEAD = /^\[Subagent update\] (s_[0-9a-z]+) — task (\d+) of (\d+) "(.*)"$/
/** A consultation's section: `[Consultation update] c_… — <agent>, consultation N of M "…"`. */
const CONSULT_HEAD = /^\[Consultation update\] (c_[0-9a-z]+) — (.+), consultation (\d+) of (\d+) "(.*)"$/

/**
 * A delivery's parts: the detached scripts' section, for `parseDelivery`, and the
 * worker updates. One delivery may carry both, scripts first.
 */
export function splitDelivery(text: string): { scripts: string; workers: WorkerUpdate[] } {
    const scripts: string[] = []
    const workers: WorkerUpdate[] = []
    let current: WorkerUpdate | null = null
    const body: string[] = []
    const close = () => {
        if (current) current.body = body.join('\n').trim()
        body.length = 0
    }
    for (const line of text.split('\n')) {
        const head = UPDATE_HEAD.exec(line)
        const consult = head ? null : CONSULT_HEAD.exec(line)
        if (head || consult) {
            close()
            current = head
                ? { handle: head[1], position: Number(head[2]), size: Number(head[3]), title: head[4], state: '', body: '' }
                : {
                      handle: consult![1],
                      agent: consult![2],
                      position: Number(consult![3]),
                      size: Number(consult![4]),
                      title: consult![5],
                      state: '',
                      body: '',
                  }
            workers.push(current)
            continue
        }
        if (!current) {
            scripts.push(line)
            continue
        }
        const state = /^state: (.+)$/.exec(line)
        if (state && !current.state) {
            current.state = state[1]
            continue
        }
        if (
            /^reply with reply_(subagent|consultation)\(/.test(line) ||
            /^\(read the whole result with get_(subagent|consultation)\(/.test(line)
        )
            continue
        body.push(line)
    }
    close()
    return { scripts: scripts.join('\n').trim(), workers }
}
