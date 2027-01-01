import type { RecentConversation, WaitingItem } from '../api/endpoints/overview'
import { zoned } from './timezone'

export const greeting = (username?: string, now = new Date()) => {
    const hour = zoned(now).getHours()
    const part = hour < 12 ? 'morning' : hour < 18 ? 'afternoon' : 'evening'
    return username ? `Good ${part}, ${username}.` : `Good ${part}.`
}

/** What a face says of its agent; what needs the person goes before what it is doing. */
export function faceState(failed: boolean, waiting: boolean, working: boolean): 'failed' | 'waiting' | 'working' | undefined {
    return failed ? 'failed' : waiting ? 'waiting' : working ? 'working' : undefined
}

export const actionFor: Record<WaitingItem['kind'], string> = { question: 'Answer', secret: 'Enter', failed: 'Fix' }

/**
 * Which agents get a face, at most `room` of them: those talked to last, then the rest in their
 * own order. The chosen one is always among them.
 */
export function faceOrder(ids: string[], recent: RecentConversation[], room: number, chosen?: string): string[] {
    const known = new Set(ids)
    const ordered = [...new Set([...recent.map((r) => r.agent_id).filter((id) => known.has(id)), ...ids])]
    const shown = ordered.slice(0, room)
    if (chosen && known.has(chosen) && !shown.includes(chosen)) shown[shown.length - 1] = chosen
    return shown
}
