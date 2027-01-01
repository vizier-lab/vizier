import { appChannel } from '../api/endpoints/apps'
import { projectHref, projectIdOf } from './projects'
import { sideChannel } from '../api/endpoints/chat'
import type {
    ChatUnread,
    NotificationFilter,
    NotificationItem,
} from '../api/endpoints/notifications'

function decoded(segment: string): string {
    try {
        return decodeURIComponent(segment)
    } catch {
        return segment
    }
}

/** The path segments of an in-app path, decoded: `['scribe', 'chat', 't1']`. */
function segmentsOf(href: string): string[] {
    const path = href.split('?')[0].replace(/\/+$/, '')
    return path.split('/').filter(Boolean).map(decoded)
}

/**
 * The app a conversation href belongs to, if it is an app's: `/apps/<id>/…`, or a chat on an
 * app's own channel (`?channel=vizier-webui-<id>`, or the old `app__<id>`). App ids are the
 * only side-channel names that count: a screen's own side channel is not an app's.
 */
export function appIdOfHref(href: string): string | null {
    const segments = segmentsOf(href)
    if (segments[0] === 'apps' && segments[1]) return segments[1]
    const query = href.slice(href.indexOf('?') + 1)
    const channel = href.includes('?') ? (new URLSearchParams(query).get('channel') ?? '') : ''
    const id = channel.startsWith(sideChannel(''))
        ? channel.slice(sideChannel('').length)
        : channel.startsWith(appChannel(''))
          ? channel.slice(appChannel('').length)
          : null
    return id && /^ap_[A-Za-z0-9_]+$/.test(id) && !id.includes('__') ? id : null
}

/** The topic a conversation href is on, decoded; both spellings carry it third. */
function topicOf(href: string): string {
    return segmentsOf(href)[2] ?? ''
}

/** A project's conversation at its own address, when the href is a chat on the project's channel. */
function projectPath(href: string): string | null {
    const id = href.includes('?') && projectIdOf(new URLSearchParams(href.slice(href.indexOf('?') + 1)).get('channel'))
    return id ? projectHref(segmentsOf(href)[0] ?? '', id, topicOf(href) || undefined) : null
}

/**
 * One spelling of an in-app path: no query, no trailing slash, nothing percent-encoded, and an
 * app conversation always as `/apps/<id>/<topic>` however it was addressed.
 */
function canonicalPath(href: string): string {
    const project = projectPath(href)
    if (project) return decoded(project)
    const app = appIdOfHref(href)
    if (app) {
        const topic = topicOf(href)
        return topic ? `/apps/${app}/${topic}` : `/apps/${app}`
    }
    return `/${segmentsOf(href).join('/')}`
}

/** Do these two in-app paths lead to the same place? */
export function samePath(a: string, b: string): boolean {
    return canonicalPath(a) === canonicalPath(b)
}

/**
 * Where a notification opens: an app's conversation beside its app, a project's in the project, else the href as given.
 * Callers without apps keep the href, which opens the conversation in the agent's chat on its
 * own channel.
 */
export function notificationHref(href: string): string {
    const project = projectPath(href)
    if (project) return project
    const app = appIdOfHref(href)
    if (!app) return href
    const topic = topicOf(href)
    return topic
        ? `/apps/${encodeURIComponent(app)}/${encodeURIComponent(topic)}`
        : `/apps/${encodeURIComponent(app)}`
}

/** Unread replies per agent, for the rail. */
export function unreadByAgent(chats: ChatUnread[]): Record<string, number> {
    const counts: Record<string, number> = {}
    // An app's conversations count on the app's tile, where they are read.
    for (const chat of chats) {
        if (appIdOfHref(chat.href)) continue
        counts[chat.agent_id] = (counts[chat.agent_id] ?? 0) + chat.unread
    }
    return counts
}

/** Unread replies in each app's conversations. */
export function unreadByApp(chats: ChatUnread[]): Record<string, number> {
    const counts: Record<string, number> = {}
    for (const chat of chats) {
        const app = appIdOfHref(chat.href)
        if (app) counts[app] = (counts[app] ?? 0) + chat.unread
    }
    return counts
}

/** Unread replies in the conversation at `href`, for its row. */
export function unreadAt(chats: ChatUnread[], href: string): number {
    return chats.find((chat) => samePath(chat.href, href))?.unread ?? 0
}

/** What the popup offers; the REST `read` filter stays for other clients. */
export type ViewFilter = Exclude<NotificationFilter, 'read'>

/** Does a row belong in the selected filter? */
export function belongs(filter: NotificationFilter, item: NotificationItem): boolean {
    if (filter === 'unread') return !item.read
    if (filter === 'read') return item.read
    return true
}

/**
 * Merge a freshly polled first page into what is already loaded: new rows go to
 * the top, rows already present are refreshed (a read flag changed in another
 * tab), and older pages stay. Ordering is by id, which is monotonic with creation
 * and breaks same-instant ties the way the server's cursor does.
 */
export function mergePage(
    existing: NotificationItem[],
    page: NotificationItem[],
    filter: NotificationFilter
): NotificationItem[] {
    const byId = new Map<number, NotificationItem>()
    for (const item of [...page, ...existing]) {
        if (!belongs(filter, item)) continue
        if (!byId.has(item.id)) byId.set(item.id, item)
    }
    return [...byId.values()].sort((a, b) => b.id - a.id)
}

/**
 * Apply this person's read choice to the loaded rows, dropping a row that no
 * longer belongs in the selected filter (read leaves Unread; unread leaves Read).
 */
export function applyRead(
    items: NotificationItem[],
    id: number,
    read: boolean,
    filter: NotificationFilter
): NotificationItem[] {
    return items.flatMap((item) => {
        if (item.id !== id) return [item]
        if (!belongs(filter, { ...item, read })) return []
        return [{ ...item, read }]
    })
}

/** Every loaded row becomes read; under Unread the list empties. */
export function applyAllRead(
    items: NotificationItem[],
    filter: NotificationFilter
): NotificationItem[] {
    if (filter === 'unread') return []
    return items.map((item) => ({ ...item, read: true }))
}

/** The entry's accessible name, so the badge is not the only carrier. */
export function entryLabel(unread: number): string {
    const parts = ['Notifications']
    if (unread > 0) parts.push(`${unread} unread`)
    return parts.join(', ')
}

/**
 * Is this row the conversation the person is looking at right now? A WebUI reply for the
 * open conversation needs no toast and no badge bump: it is already on screen.
 */
export function isViewing(
    item: NotificationItem,
    path: string | null | undefined
): boolean {
    // A reply in the open conversation.
    if (!path || item.category !== 'chat_reply') return false
    return samePath(item.href, path)
}
