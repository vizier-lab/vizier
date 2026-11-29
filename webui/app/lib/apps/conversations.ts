// The conversations of one app with its driver (spec 072 frame K): the person's own, newest
// first, then those its schedules post into.

import type { ConversationItem } from '../../api/endpoints/conversations'

/** A schedule posts into `sched-<name>`, one conversation reused on every run. */
export const SCHEDULE_TOPIC = 'sched-'

export type AppConversation = {
    topic: string
    title: string
    /** Absent for a conversation with nothing in it yet. */
    at?: string
}

export function appConversations(items: ConversationItem[], appId: string, current: string) {
    const mine = items.filter((c) => c.kind === 'app' && c.channel.endsWith(`__${appId}`))
    const rows: AppConversation[] = mine.map((c) => ({ topic: c.latest_topic, title: c.title, at: c.last_activity }))
    // The one open now is listed even before its first message.
    if (!rows.some((c) => c.topic === current)) rows.unshift({ topic: current, title: '' })
    rows.sort((a, b) => (b.at ? Date.parse(b.at) : Infinity) - (a.at ? Date.parse(a.at) : Infinity))
    return {
        own: rows.filter((c) => !c.topic.startsWith(SCHEDULE_TOPIC)),
        scheduled: rows
            .filter((c) => c.topic.startsWith(SCHEDULE_TOPIC))
            // A schedule's conversation goes by the schedule's name.
            .map((c) => ({ ...c, title: c.topic.slice(SCHEDULE_TOPIC.length) })),
    }
}
