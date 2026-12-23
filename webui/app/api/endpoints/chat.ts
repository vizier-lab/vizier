import { api, paged, request, type Page } from '../client'
import type { PromptMark } from '../../lib/prompts'
import type { components } from '../schema'
import type {
    ChatMessage,
    DetachedScriptDetail,
    DetachedScriptSnapshot,
    ModelOverride,
    SessionFileRecord,
    SubagentSnapshot,
    Topic,
} from '../frames'
import { transport } from '../transport'

/** The channel every WebUI conversation lives on. */
export const CHANNEL = 'vizier-webui'

/** A side channel: chats a screen keeps for itself, left out of the main conversation list. */
export const sideChannel = (name: string) => `${CHANNEL}-${name}`

const base = (agentId: string, topicId: string, channel: string = CHANNEL) =>
    `/agents/${agentId}/channel/${encodeURIComponent(channel)}/topic/${encodeURIComponent(topicId)}`

export const listTopics = (agentId: string, channel: string = CHANNEL) =>
    api.get<Topic[]>(`/agents/${agentId}/channel/${encodeURIComponent(channel)}/topics`)

export const topicDetail = (agentId: string, topicId: string, channel: string = CHANNEL) =>
    api.get<Topic>(`${base(agentId, topicId, channel)}/detail`)

export interface HistoryCursor {
    /** Read another channel (`discord__123`) instead of the WebUI's own. Read-only. */
    channel?: string
    before?: string
    before_seq?: number | null
    limit?: number
    /** Read back to this entry (inclusive), everything up to `before`, whatever `limit` says. */
    since?: string
    since_seq?: number | null
}

/** Entries in stored order; with `before`, the page ending just before that entry. */
export function topicHistory(agentId: string, topicId: string, cursor: HistoryCursor = {}) {
    const qs = new URLSearchParams()
    if (cursor.before) qs.set('before', cursor.before)
    if (cursor.before_seq != null) qs.set('before_seq', String(cursor.before_seq))
    if (cursor.limit) qs.set('limit', String(cursor.limit))
    if (cursor.since) qs.set('since', cursor.since)
    if (cursor.since != null && cursor.since_seq != null) qs.set('since_seq', String(cursor.since_seq))
    return api.get<ChatMessage[]>(`${base(agentId, topicId, cursor.channel)}/history?${qs}`)
}

/** Every message the person sent in the topic, oldest first: the prompt ruler's marks. */
export const topicPrompts = (agentId: string, topicId: string, channel: string = CHANNEL) =>
    api.get<PromptMark[]>(`${base(agentId, topicId, channel)}/prompts`)

/** The topic's detached scripts: the running ones, then the last 50 that ended. Read-only. */
export const topicDetachedScripts = (agentId: string, topicId: string, channel: string = CHANNEL) =>
    api.get<DetachedScriptSnapshot[]>(`${base(agentId, topicId, channel)}/detached-scripts`)

/** One script with its code, its calls and, once final, its report. */
export const detachedScript = (agentId: string, topicId: string, scriptId: string, channel: string = CHANNEL) =>
    api.get<DetachedScriptDetail>(
        `${base(agentId, topicId, channel)}/detached-scripts/${encodeURIComponent(scriptId)}`
    )

/** The topic's workers: the running and asking ones, then the last 50 that ended. Read-only. */
export const topicSubagents = (agentId: string, topicId: string, channel: string = CHANNEL) =>
    api.get<SubagentSnapshot[]>(`${base(agentId, topicId, channel)}/subagents`)

/** One worker with its whole task and result. */
export const subagent = (agentId: string, topicId: string, id: string, channel: string = CHANNEL) =>
    api.get<SubagentSnapshot>(`${base(agentId, topicId, channel)}/subagents/${encodeURIComponent(id)}`)

/** A worker's own conversation, in stored order: its steps. */
export const subagentHistory = (agentId: string, topicId: string, id: string, channel: string = CHANNEL) =>
    api.get<ChatMessage[]>(`${base(agentId, topicId, channel)}/subagents/${encodeURIComponent(id)}/history`)

export const topicFiles = (
    agentId: string,
    topicId: string,
    offset = 0,
    limit = 100,
    channel: string = CHANNEL
) =>
    paged<SessionFileRecord>(`${base(agentId, topicId, channel)}/files`, { offset, limit }) as Promise<
        Page<SessionFileRecord>
    >

export const deleteTopic = (agentId: string, topicId: string, channel: string = CHANNEL) =>
    api.delete(base(agentId, topicId, channel))

export const renameTopic = (
    agentId: string,
    topicId: string,
    title: string,
    channel: string = CHANNEL
) => api.patch<Topic>(base(agentId, topicId, channel), { title })

export const restartAgent = (agentId: string) => api.post(`/agents/${agentId}/restart`)

export type ChatModelOverride = ModelOverride
export type RestChatRequest = Omit<components['schemas']['ChatRequest'], 'model_override'> & { model_override?: ModelOverride }

export const postChat = (agentId: string, body: RestChatRequest, signal?: AbortSignal) =>
    request<components['schemas']['ChatResponse']>('POST', `/agents/${encodeURIComponent(agentId)}/chat`, body, { signal })

export type SideChatRequest = components['schemas']['BtwRequest']
export type SideChatResponse = components['schemas']['BtwResponse']

/** Asks one off-the-record question beside a conversation. Nothing is saved except usage. */
export const askSideChat = (agentId: string, body: SideChatRequest, signal?: AbortSignal) =>
    request<SideChatResponse>('POST', `/agents/${agentId}/btw`, body, { signal })

/** One version of an interactive page, as the page route lists it. */
export interface UiPageVersion {
    version: number
    size: number
    origin: 'full' | 'edits'
    base_version: number | null
    created_at: number
    verification: UiVerification
}

/** A version's check. */
export type UiVerification =
    | { state: 'pending' }
    | { state: 'unverified'; reason: 'no_tab' | 'timeout' | 'closed' }
    | { state: 'clean'; observed_ms?: number }
    | { state: 'problems'; observed_ms?: number; problems: { kind: string; message: string; source?: string; line?: number; column?: number; detail?: string }[] }

export interface UiPage {
    page_id: string
    title: string
    latest_version: number
    state: unknown
    state_seq: number
    versions: UiPageVersion[]
}

export const getUiPage = (agentId: string, topicId: string, pageId: string, channel: string = CHANNEL) =>
    api.get<UiPage>(`${base(agentId, topicId, channel)}/pages/${encodeURIComponent(pageId)}`)

/** A version's HTML source, as text. */
export const uiPageSource = async (agentId: string, topicId: string, pageId: string, version: number, channel: string = CHANNEL) =>
    (await transport.fetchFile(`${base(agentId, topicId, channel)}/pages/${encodeURIComponent(pageId)}/versions/${version}`)).text()

/** Where to load a frame of one version from: a ten-minute ticket path with no credential. */
export const uiFrameTicket = (agentId: string, topicId: string, pageId: string, version: number, channel: string = CHANNEL) =>
    api.get<{ path: string; expires_at: number }>(
        `${base(agentId, topicId, channel)}/pages/${encodeURIComponent(pageId)}/versions/${version}/frame`
    )
