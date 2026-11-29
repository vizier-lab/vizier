import { appChannel } from '../api/endpoints/apps'
import type { ConversationItem } from '../api/endpoints/conversations'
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

/** The app of a listed channel (`app__<user>__<app id>`) or a wire one (`app__<app id>`). */
const appOf = (channel: string) => channel.slice(channel.lastIndexOf('__') + 2)

/** The app named by a chat address's `?channel=`: only a conversation that left its app has one. */
export function outsideApp(search: URLSearchParams): string | null {
    const channel = search.get('channel') ?? ''
    return channel.startsWith(appChannel('')) ? channel.slice(appChannel('').length) || null : null
}

/**
 * Whether a listed conversation is the one on screen: a WebUI topic by its id, a platform one by
 * its channel, an app's by both.
 */
export function isCurrentConversation(c: ConversationItem, here: { topic?: string; channel?: string | null }): boolean {
    if (here.channel?.startsWith(appChannel('')))
        return c.kind === 'app' && appOf(c.channel) === appOf(here.channel) && c.latest_topic === here.topic
    if (here.channel) return c.channel === here.channel
    return c.kind === 'webui' && c.latest_topic === here.topic
}

/**
 * Where a conversation opens: a WebUI topic in the chat; an app's beside the app (spec 072); a
 * Discord or Telegram one read-only; a consultation (spec 064) read-only too, at its newest
 * consultation.
 */
export function conversationHref(agentId: string, c: ConversationItem): string {
    if (c.kind === 'webui') return `/${agentId}/chat/${encodeURIComponent(c.latest_topic)}`
    if (c.kind === 'app') {
        const appId = encodeURIComponent(appOf(c.channel))
        const topic = encodeURIComponent(c.latest_topic)
        // The conversations of a removed app (FR-034), or of an app this agent drives no longer
        // (FR-012), stay with the agent, in its ordinary chat.
        return c.removed || c.former ? `/${agentId}/chat/${topic}?channel=${appChannel(appId)}` : `/apps/${appId}/${topic}`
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
