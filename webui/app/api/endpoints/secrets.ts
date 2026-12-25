import { api } from '../client'
import type { components } from '../schema'

/** One secret as the server reports it: a name, its mask, who changed it when, and what uses it. */
export type SecretItem = components['schemas']['SecretItem']

/** A connection that refers to a secret. `agents` is how many are connected, for a global server. */
export type SecretUse = components['schemas']['SecretUse']

/** With `limit`, the server also sends `total` and `counts` (the secrets table's paging). */
export type SecretList = { items: SecretItem[]; total?: number; counts?: Record<string, number> }

/** `created` when the name was new, `replaced` when it existed. */
export type SecretWrite = { status: 'created' | 'replaced'; secret: SecretItem }

export type SecretEvent = {
    id: string
    name: string
    action: 'created' | 'replaced' | 'deleted'
    actor: { user: string } | { agent: string }
    actor_name: string
    at: string
}

export type SecretEventList = { items: SecretEvent[] }

/** One place secrets are kept: an agent's, or the install's. No call returns a value. */
export type SecretStore = {
    /** The list's path, for paging. */
    path: string
    /** Names, masks and last change. */
    list: () => Promise<SecretList>
    /** Create or replace: the name is in the path, the body only the value. */
    set: (name: string, value: string) => Promise<SecretWrite>
    remove: (name: string) => Promise<unknown>
    /** Newest first. The server caps `limit` at 100. */
    events: (limit: number) => Promise<SecretEventList>
}

const store = (path: string, events: string): SecretStore => ({
    path,
    list: () => api.get<SecretList>(path),
    set: (name, value) => api.put<SecretWrite>(`${path}/${encodeURIComponent(name)}`, { value }),
    remove: (name) => api.delete(`${path}/${encodeURIComponent(name)}`),
    events: (limit) => api.get<SecretEventList>(`${events}?limit=${limit}`),
})

export const agentSecrets = (agentId: string): SecretStore => {
    const path = `/agents/${encodeURIComponent(agentId)}/secrets`
    return store(path, `${path}/events`)
}

export const globalSecrets: SecretStore = store('/global-secrets', '/global-secret-events')
