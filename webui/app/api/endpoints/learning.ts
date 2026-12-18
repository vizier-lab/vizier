import { api } from '../client'
import type { CycleState } from './dream'

export interface LearningChange {
    kind: 'memory' | 'function' | 'skill' | 'task'
    action: 'created' | 'updated' | 'deleted'
    /** The memory's bundle; empty for the other kinds. */
    bundle: string
    name: string
    seq: number
    /** False once it is gone. */
    exists: boolean
}

export interface ReflectionItem {
    type: 'reflection'
    id: string
    at: string
    /** Null when the person may not open the chat, or it was deleted. */
    chat: { title: string; channel: string; href: string } | null
    learned: string[]
    noticed: string[]
    changes: LearningChange[]
    /** Null until a dream reviewed the entry. */
    reviewed: { cycle_id: string; at: string | null } | null
    cost_usd: number | null
}

export interface DreamItem {
    type: 'dream'
    cycle_id: string
    started_at: string
    ended_at: string | null
    state: CycleState
    reviewed_entries: number
    /** Chats read by a dream from before the journal. */
    sessions_read: number
    duration_ms: number | null
    report: string | null
    changes: LearningChange[]
    /** Changes left out of `changes`. */
    more: number
    model: string | null
    cost_usd: number | null
}

export type LearningItem = ReflectionItem | DreamItem

export interface LearningPage {
    items: LearningItem[]
    next: string | null
}

const base = (agentId: string) => `/agents/${encodeURIComponent(agentId)}/learning`

export const learningPage = (agentId: string, before?: string, limit = 20) =>
    api.get<LearningPage>(`${base(agentId)}?limit=${limit}${before ? `&before=${encodeURIComponent(before)}` : ''}`)

export const learningEntry = (agentId: string, id: string) => api.get<LearningItem>(`${base(agentId)}/${encodeURIComponent(id)}`)
