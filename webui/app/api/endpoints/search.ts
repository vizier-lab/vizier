import { api } from '../client'

/** What the server searches, in the order its groups arrive. */
export type SearchKind = 'chats' | 'messages' | 'memory' | 'artifacts' | 'skills' | 'functions' | 'schedules' | 'triggers' | 'connections'

/** Where a result opens: a route key and its params, mapped to a path by `screens/search/targets`. */
export type SearchTarget = { route: string; params: Record<string, string> }

export type SearchResult = {
    kind: SearchKind
    id: string
    title: string
    agent: { id: string; name: string }
    excerpt?: string
    /** Character ranges to show bold: in `excerpt` when there is one, otherwise in `title`. */
    matches?: [number, number][]
    at?: string
    target: SearchTarget
    facts?: { author?: 'person' | 'agent'; size?: number; next_run?: string | null; needs_person?: boolean; family?: 'channel' | 'addon' | 'mcp' }
}

export type SearchGroup = { kind: SearchKind; total: number; results: SearchResult[]; next?: string }

export type SearchResponse = { groups: SearchGroup[]; indexing: boolean }

export function search(q: string, options: { agent?: string; kinds?: SearchKind[]; cursor?: string; limit?: number }, signal?: AbortSignal) {
    const query = new URLSearchParams({ q })
    if (options.agent) query.set('agent', options.agent)
    for (const kind of options.kinds ?? []) query.append('kind', kind)
    if (options.cursor) query.set('cursor', options.cursor)
    if (options.limit) query.set('limit', String(options.limit))
    return api.get<SearchResponse>(`/search?${query}`, signal)
}
