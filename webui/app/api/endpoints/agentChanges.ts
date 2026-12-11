import { api } from '../client'
import type { components } from '../schema'

export type AgentChange = components['schemas']['AgentChangeItem']
export type AgentChangePage = components['schemas']['AgentChangePage']

/** What agents changed on the person's agents, or for them, newest first. */
export const listAgentChanges = (agent?: string, before?: string) => {
    const qs = new URLSearchParams()
    if (agent) qs.set('agent', agent)
    if (before) qs.set('before', before)
    const query = qs.toString()
    return api.get<AgentChangePage>(`/agent-changes${query ? `?${query}` : ''}`)
}
