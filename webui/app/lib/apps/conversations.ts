// The conversations of one app with its driver: ordinary ones, newest first.

import type { ConversationItem } from '../../api/endpoints/conversations'

export type AppConversation = {
    topic: string
    title: string
    /** Absent for a conversation with nothing in it yet. */
    at?: string
}

/** The listed conversations among `topics`, the app's with its driver. */
export function appConversations(items: ConversationItem[], topics: string[], current: string): AppConversation[] {
    const own = new Set(topics)
    const rows: AppConversation[] = items
        .filter((c) => c.kind === 'webui' && own.has(c.latest_topic))
        .map((c) => ({ topic: c.latest_topic, title: c.title, at: c.last_activity }))
    // The one open now is listed even before its first message.
    if (!rows.some((c) => c.topic === current)) rows.unshift({ topic: current, title: '' })
    return rows.sort((a, b) => (b.at ? Date.parse(b.at) : Infinity) - (a.at ? Date.parse(a.at) : Infinity))
}
