import { api } from '../client'

/** `consultation`: another agent's consultations of this one, read-only, for its editors.
 * `app`: a conversation of one of the caller's apps with this agent. */
export type ConversationKind = 'webui' | 'discord' | 'telegram' | 'whatsapp' | 'consultation' | 'app'

export type ConversationItem = {
    channel: string
    kind: ConversationKind
    title: string
    place: string
    topics: number
    last_activity: string
    /** The WebUI or app topic to open; a Discord or Telegram conversation has none. */
    latest_topic: string
    /** An app conversation whose app was removed: it opens in the agent's ordinary chat. */
    removed?: boolean
    /** An app conversation with an agent that drives the app no longer: it opens the same way. */
    former?: boolean
    /** You pinned it to the top of this agent's list; only you see it. */
    pinned?: boolean
}

export type ConversationPage = {
    items: ConversationItem[]
    counts: { all: number; webui: number; discord: number; telegram: number; whatsapp: number; consultation?: number; app?: number }
    total: number
    next?: string | null
}

export function listConversations(
    agentId: string,
    query: { q?: string; channel?: ConversationKind | 'all'; cursor?: string; limit?: number; pinned?: boolean },
    signal?: AbortSignal
) {
    const qs = new URLSearchParams()
    if (query.pinned) qs.set('pinned', 'true')
    if (query.q) qs.set('q', query.q)
    if (query.channel && query.channel !== 'all') qs.set('channel', query.channel)
    if (query.cursor) qs.set('cursor', query.cursor)
    qs.set('limit', String(query.limit ?? 25))
    return api.get<ConversationPage>(`/agents/${encodeURIComponent(agentId)}/conversations?${qs}`, signal)
}

/** Pin one of the agent's conversations to the top of your list, or unpin it. A WebUI chat is one
 * topic of a channel every chat of yours shares, so it is named by both. */
export const pinConversation = (agentId: string, conversation: Pick<ConversationItem, 'channel' | 'latest_topic'>, pinned: boolean) =>
    api.put<void>(`/agents/${encodeURIComponent(agentId)}/conversations/pin`, {
        channel: conversation.channel,
        topic: conversation.latest_topic,
        pinned,
    })
