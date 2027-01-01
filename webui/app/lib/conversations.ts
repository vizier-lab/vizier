import { appChannel } from '../api/endpoints/apps'
import { sideChannel } from '../api/endpoints/chat'
import type { ConversationItem } from '../api/endpoints/conversations'
import { projectHref, projectIdOf } from './projects'
import { zoned } from './timezone'

export type DayGroup = 'Today' | 'Yesterday' | 'Older'

/** Which of the picker's sections a conversation belongs in. */
export function dayGroup(at: string, now: Date = new Date()): DayGroup {
    const day = (d: Date) => new Date(d.getFullYear(), d.getMonth(), d.getDate()).getTime()
    const days = Math.round((day(zoned(now)) - day(zoned(at))) / 86_400_000)
    return days <= 0 ? 'Today' : days === 1 ? 'Yesterday' : 'Older'
}

/** The sections in display order, leaving out the empty ones. */
export function sections(items: ConversationItem[], now: Date = new Date()) {
    const groups: Record<DayGroup, ConversationItem[]> = { Today: [], Yesterday: [], Older: [] }
    for (const item of items) groups[dayGroup(item.last_activity, now)].push(item)
    return (['Today', 'Yesterday', 'Older'] as const).map((label) => ({ label, items: groups[label] })).filter((g) => g.items.length)
}

/** "14:02" for today and yesterday's rows, a short date for older ones. */
export function rowTime(at: string, now: Date = new Date()): string {
    const d = zoned(at)
    if (dayGroup(at, now) === 'Older') return d.toLocaleDateString('en-US', { month: 'short', day: 'numeric' })
    return `${String(d.getHours()).padStart(2, '0')}:${String(d.getMinutes()).padStart(2, '0')}`
}

/** The wire channel of an app conversation's listed slug: `http__<user>__<side channel>`, or
 * `app__<user>__<app id>` for one an app left behind. */
const wireChannel = (listed: string) => {
    const tail = listed.slice(listed.lastIndexOf('__') + 2)
    return listed.startsWith('http__') ? tail : appChannel(tail)
}

const isAppChannel = (channel: string) => channel.startsWith(appChannel('')) || channel.startsWith(sideChannel(''))

/** The app chat named by a chat address's `?channel=`: one opened away from its app. */
export function outsideApp(search: URLSearchParams): string | null {
    const channel = search.get('channel') ?? ''
    return isAppChannel(channel) && channel !== appChannel('') && channel !== sideChannel('') ? channel : null
}

/**
 * Whether a listed conversation is the one on screen: a WebUI topic by its id, a platform one by
 * its channel, an app's by both.
 */
export function isCurrentConversation(c: ConversationItem, here: { topic?: string; channel?: string | null }): boolean {
    if (here.channel && isAppChannel(here.channel))
        return c.kind === 'app' && wireChannel(c.channel) === here.channel && c.latest_topic === here.topic
    if (here.channel) return c.channel === here.channel
    return c.kind === 'webui' && c.latest_topic === here.topic
}

/**
 * Where a conversation opens: a WebUI topic in the chat; an app's beside the app; a project's in it; a
 * Discord or Telegram one read-only; a consultation read-only too, at its newest
 * consultation.
 */
export function conversationHref(agentId: string, c: ConversationItem): string {
    if (c.kind === 'webui') return `/${agentId}/chat/${encodeURIComponent(c.latest_topic)}`
    if (c.kind === 'app') {
        const project = projectIdOf(wireChannel(c.channel))
        if (project) return projectHref(agentId, project, c.latest_topic)
        const topic = encodeURIComponent(c.latest_topic)
        return `/${agentId}/chat/${topic}?channel=${encodeURIComponent(wireChannel(c.channel))}`
    }
    const read = `/${agentId}/chat/read?channel=${encodeURIComponent(c.channel)}`
    return c.kind === 'consultation' ? `${read}&topic=${encodeURIComponent(c.latest_topic)}` : read
}

export type SidebarGroup = 'Today' | 'Yesterday' | 'This week' | 'Earlier'

const startOfDay = (d: Date) => new Date(d.getFullYear(), d.getMonth(), d.getDate()).getTime()

/** The sidebar's sections: the picker's two days, then the rest of the last week, then everything older. */
export function sidebarSections(items: ConversationItem[], now: Date = new Date()) {
    const groups: Record<SidebarGroup, ConversationItem[]> = { Today: [], Yesterday: [], 'This week': [], Earlier: [] }
    for (const item of items) {
        const days = Math.round((startOfDay(zoned(now)) - startOfDay(zoned(item.last_activity))) / 86_400_000)
        groups[days <= 0 ? 'Today' : days === 1 ? 'Yesterday' : days < 7 ? 'This week' : 'Earlier'].push(item)
    }
    return (['Today', 'Yesterday', 'This week', 'Earlier'] as const).map((label) => ({ label, items: groups[label] })).filter((g) => g.items.length)
}

/** The sidebar's short time: "now", "12m", "2h" today, the clock for yesterday, the weekday this week, a date after. */
export function sidebarTime(at: string | number, now: Date = new Date()): string {
    const d = zoned(at)
    const mins = Math.floor((now.getTime() - new Date(at).getTime()) / 60_000)
    const days = Math.round((startOfDay(zoned(now)) - startOfDay(d)) / 86_400_000)
    if (days <= 0) return mins < 1 ? 'now' : mins < 60 ? `${mins}m` : `${Math.floor(mins / 60)}h`
    if (days === 1) return `${String(d.getHours()).padStart(2, '0')}:${String(d.getMinutes()).padStart(2, '0')}`
    if (days < 7) return d.toLocaleDateString('en-US', { weekday: 'short' })
    return d.toLocaleDateString('en-US', { month: 'short', day: 'numeric' })
}

export const UNTITLED = 'Untitled conversation'

/** A conversation's name, or a generic one while it has none (the server says "Untitled", or leaves the topic's id). */
export function conversationTitle(title: string | undefined | null, topic?: string): string {
    const t = title?.trim()
    return !t || t === 'Untitled' || t === topic ? UNTITLED : t
}
