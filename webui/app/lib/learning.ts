import type { DreamItem, LearningChange, LearningItem } from '../api/endpoints/learning'
import { entityHref } from './entityLinks'
import { docHref } from './memoryTree'
import { zoned } from './timezone'

export const itemId = (item: LearningItem) => (item.type === 'dream' ? item.cycle_id : item.id)
export const itemAt = (item: LearningItem) => (item.type === 'dream' ? item.started_at : item.at)

/** The newest page over what is already shown, newest first: older items stay loaded. */
export function merge(have: LearningItem[], newest: LearningItem[]): LearningItem[] {
    const fresh = new Set(newest.map(itemId))
    return [...newest, ...have.filter((item) => !fresh.has(itemId(item)))].sort(
        (a, b) => new Date(itemAt(b)).getTime() - new Date(itemAt(a)).getTime()
    )
}

/** Calendar days between two moments on the instance's clock: 0 for the same day. */
function daysBetween(at: string, now: Date): number {
    const midnight = (d: Date) => new Date(d.getFullYear(), d.getMonth(), d.getDate()).getTime()
    return Math.round((midnight(zoned(now)) - midnight(zoned(at))) / 86_400_000)
}

export const clock = (at: string) => zoned(at).toLocaleTimeString('en-GB', { hour: '2-digit', minute: '2-digit' })
const date = (at: string) => zoned(at).toLocaleDateString('en-US', { month: 'short', day: 'numeric' })

/** The day it falls on, as text that sorts: "2026-12-14". */
export const dayOf = (at: string) => zoned(at).toLocaleDateString('en-CA')

/** "Today", "Yesterday", "Mon 14 Dec". */
export function dayTitle(at: string, now: Date = new Date()): string {
    const days = daysBetween(at, now)
    if (days === 0) return 'Today'
    if (days === 1) return 'Yesterday'
    const d = zoned(at)
    const part = (options: Intl.DateTimeFormatOptions) => d.toLocaleDateString('en-US', options)
    const year = d.getFullYear() === zoned(now).getFullYear() ? '' : ` ${d.getFullYear()}`
    return `${part({ weekday: 'short' })} ${d.getDate()} ${part({ month: 'short' })}${year}`
}

/** "today at 03:00", "yesterday at 03:00", "on Dec 14 at 03:00". */
export function pastMoment(at: string, now: Date = new Date()): string {
    const days = daysBetween(at, now)
    const day = days === 0 ? 'today' : days === 1 ? 'yesterday' : `on ${date(at)}`
    return `${day} at ${clock(at)}`
}

/** "today at 15:00", "tonight at 03:00", "on Dec 20 at 03:00". */
export function nextMoment(at: string, now: Date = new Date()): string {
    const days = -daysBetween(at, now)
    const day = days <= 0 ? 'today' : days === 1 ? (zoned(at).getHours() < 6 ? 'tonight' : 'tomorrow') : `on ${date(at)}`
    return `${day} at ${clock(at)}`
}

export interface LearningDay {
    /** The day on the instance's clock: "2026-12-18". */
    key: string
    title: string
    summary: string
    items: LearningItem[]
}

/** "Learned from 3 chats", or what there is when nothing was learned. */
export function daySummary(items: LearningItem[]): string {
    // Chats that cannot be named are one: nothing says whether two of them are the same.
    const chats = new Set(items.flatMap((item) => (item.type === 'reflection' && item.learned.length ? [item.chat?.href ?? ''] : [])))
    if (chats.size) return `Learned from ${chats.size} chat${chats.size === 1 ? '' : 's'}`
    return items.some((item) => item.type === 'dream') ? 'Only a dream' : ''
}

/** The items, newest first, under the days they were written on. */
export function byDay(items: LearningItem[], now: Date = new Date()): LearningDay[] {
    const days: { key: string; items: LearningItem[] }[] = []
    for (const item of items) {
        const d = zoned(itemAt(item))
        const key = `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, '0')}-${String(d.getDate()).padStart(2, '0')}`
        const last = days.at(-1)
        if (last?.key === key) last.items.push(item)
        else days.push({ key, items: [item] })
    }
    return days.map(({ key, items }) => ({ key, items, title: dayTitle(itemAt(items[0]), now), summary: daySummary(items) }))
}

/** What a dream did, in one line. `reviewing` is how many entries a running one works through. */
export function dreamHeadline(dream: DreamItem, reviewing?: number | null): string {
    const entries = (n: number) => `${n} ${n === 1 ? 'entry' : 'entries'}`
    const memories = dream.changes.filter((c) => c.kind === 'memory').length
    if (dream.state === 'running') return reviewing ? `Reviewing ${entries(reviewing)}` : 'Reviewing what it learned'
    if (dream.state === 'failed') return 'Stopped before it finished'
    const tidied = memories ? `${memories} ${memories === 1 ? 'memory' : 'memories'}` : ''
    // A dream from before the journal read chats.
    if (!dream.reviewed_entries && dream.sessions_read) {
        const read = `Reread ${dream.sessions_read} chat${dream.sessions_read === 1 ? '' : 's'}`
        return tidied ? `${read} and changed ${tidied}` : read
    }
    const reviewed = `Reviewed ${entries(dream.reviewed_entries)}`
    if (tidied) return `${reviewed} and tidied ${tidied}`
    const other = dream.changes.length
    return other ? `${reviewed} and made ${other} change${other === 1 ? '' : 's'}` : reviewed
}

/** The line above the days: what waits for a dream, or why nothing is being learned. */
export function leadLine({ unreviewed, nextDream, now }: { unreviewed: number; nextDream?: string | null; now?: Date }): string {
    const next = nextDream ? `The next dream runs ${nextMoment(nextDream, now)}.` : 'Dreaming is off.'
    if (!unreviewed) return `Everything here has been reviewed. ${next}`
    return `${unreviewed} ${unreviewed === 1 ? 'entry is' : 'entries are'} waiting to be reviewed. ${next}`
}

export const CHANGE_KIND: Record<LearningChange['kind'], string> = { memory: 'Memory', function: 'Function', skill: 'Skill', task: 'Schedule' }
export const CHANGE_WORD: Record<LearningChange['action'], string> = { created: 'New', updated: 'Updated', deleted: 'Removed' }

/** "vizier/releasing" for a memory, the name for anything else. */
export const changeName = (c: LearningChange) => (c.kind === 'memory' && c.bundle !== 'default' ? `${c.bundle}/${c.name}` : c.name)

/** Where a change opens; none for something that is gone. */
export function changeHref(agentId: string, c: LearningChange): string | undefined {
    if (!c.exists) return undefined
    return c.kind === 'memory' ? docHref(agentId, c.bundle, c.name) : entityHref(agentId, c.kind, c.name)
}

/** Where a saved version is explained in the journal: its reflection's entry, or its dream. */
export function journalLink(agentId: string, from: { entry?: string; cycle?: string }): { label: string; href: string } | undefined {
    if (from.entry) return { label: 'See what it learned', href: `/${agentId}/learning?entry=${encodeURIComponent(from.entry)}` }
    if (from.cycle) return { label: 'See the dream', href: `/${agentId}/learning?cycle=${encodeURIComponent(from.cycle)}` }
    return undefined
}
