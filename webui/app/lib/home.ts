import type { RecentConversation, WaitingItem } from '../api/endpoints/overview'
import { zoned } from './timezone'

/** The most the server lists as waiting, so a full list may be longer than it says. */
const WAITING_MAX = 10
const WORDS = ['', 'One', 'Two', 'Three', 'Four', 'Five', 'Six', 'Seven', 'Eight', 'Nine']

export const greeting = (username?: string, now = new Date()) => {
    const hour = zoned(now).getHours()
    const part = hour < 12 ? 'morning' : hour < 18 ? 'afternoon' : 'evening'
    return username ? `Good ${part}, ${username}.` : `Good ${part}.`
}

/** Home's headline: what waits, or a greeting when nothing does. */
export function headline(waiting: number, username?: string): string {
    if (waiting === 0) return greeting(username)
    if (waiting >= WAITING_MAX) return 'Ten or more things need you.'
    return waiting === 1 ? 'One thing needs you.' : `${WORDS[waiting]} things need you.`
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
