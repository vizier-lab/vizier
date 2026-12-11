import { api } from '../client'

export type Overview = {
    agents: { total: number; live: number; failed: number }
    cost_today_usd: number
    accounting_since?: string | null
}

export type Rank = 'most_active' | 'mine' | 'live' | 'failed'

export type ActivityRow = { agent_id: string | null; label: string; turns: number[]; live: boolean }

export type Activity = {
    hours: string[]
    rows: ActivityRow[]
    all?: ActivityRow | null
    agent_total: number
    today_by_kind?: { chat: number; scheduled: number; dream_stages: number; background: number } | null
}

export const getOverview = () => api.get<Overview>('/overview')
export const getActivity = (rank: Rank) => api.get<Activity>(`/overview/activity?rank=${rank}`)

/** Without the "All N" row: up to six agents, for Home's small grid. */
export const getActivityRows = (rank: Rank = 'most_active') => api.get<Activity>(`/overview/activity?rank=${rank}&all=false`)

export type WaitingItem = {
    kind: 'question' | 'secret' | 'failed'
    agent_id: string
    title: string
    detail?: string | null
    href: string
    at: string
}

export type RecentConversation = {
    agent_id: string
    channel: string
    kind: 'webui' | 'discord' | 'telegram' | 'whatsapp' | 'consultation' | 'app'
    title: string
    place: string
    topics: number
    last_activity: string
    latest_topic: string
    working: boolean
    href: string
}

export const getWaiting = () => api.get<WaitingItem[]>('/overview/waiting')
export const getRecent = (limit = 5) => api.get<RecentConversation[]>(`/overview/recent?limit=${limit}`)
