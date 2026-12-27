import { api } from '../client'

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
