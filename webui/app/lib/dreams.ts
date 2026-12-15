import type { DreamChange, DreamCycle, DreamNight } from '../api/endpoints/dream'
import { docHref } from './memoryTree'
import { zoned } from './timezone'

/** "Oct 20" for a plain date. */
export const nightDate = (date: string) => new Date(`${date}T00:00:00`).toLocaleDateString('en-US', { month: 'short', day: 'numeric' })

/** "Oct 20, 3 memories, Core changed": what a night says when it is pointed at. */
export function nightHint(n: DreamNight): string {
    const day = nightDate(n.date)
    if (!n.cycle_id) return `${day}, no dream`
    if (n.state === 'running') return `${day}, dreaming now`
    const parts = [day]
    if (n.state === 'failed') parts.push('failed')
    if (n.memories || n.state !== 'failed') parts.push(`${n.memories} ${n.memories === 1 ? 'memory' : 'memories'}`)
    if (n.core) parts.push('Core changed')
    return parts.join(', ')
}

/** What a night is called in the list: "Last night", "Yesterday", "Saturday", "Oct 20". */
export function cycleTitle(startedAt: string, now: Date = new Date()): string {
    const at = zoned(startedAt)
    const today = zoned(now)
    const midnight = (d: Date) => new Date(d.getFullYear(), d.getMonth(), d.getDate()).getTime()
    const days = Math.round((midnight(today) - midnight(at)) / 86_400_000)
    if (days === 0) return at.getHours() < 12 ? 'Last night' : 'Today'
    if (days === 1) return 'Yesterday'
    if (days < 7) return at.toLocaleDateString('en-US', { weekday: 'long' })
    return at.toLocaleDateString('en-US', { month: 'short', day: 'numeric' })
}

/** "03:00, read 9 conversations". */
export function cycleText(c: Pick<DreamCycle, 'started_at' | 'sessions_read'>): string {
    const at = zoned(c.started_at).toLocaleTimeString('en-GB', { hour: '2-digit', minute: '2-digit' })
    return `${at}, read ${c.sessions_read} conversation${c.sessions_read === 1 ? '' : 's'}`
}

/**
 * Where a change leads: the document in Memory. A change to Core opens the document it touched,
 * the soul or whatever else the agent keeps there.
 */
export function changeHref(agentId: string, c: DreamChange): string {
    if (c.kind === 'core') return docHref(agentId, c.bundle ?? 'core', c.path ?? 'soul')
    return docHref(agentId, c.bundle ?? '', c.path ?? '')
}

export const changeKind = (c: DreamChange): string => ({ wrote: 'New', revised: 'Revised', removed: 'Removed', core: 'Core' })[c.kind]
