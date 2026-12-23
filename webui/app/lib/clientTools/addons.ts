import { create } from 'zustand'
import { listIntegrations, type IntegrationItem } from '../../api/endpoints/integrations'

// The addons each agent has switched on, for the tools and buttons this app offers with them.
// Requests declare tools without waiting, so they are read ahead of time.

type Addon = Pick<IntegrationItem, 'kind' | 'enabled'>

export const useAddons = create<{ byAgent: Record<string, ReadonlySet<string>> }>(() => ({ byAgent: {} }))

export const hasAddon = (agentId: string, kind: string) => !!useAddons.getState().byAgent[agentId]?.has(kind)

export function setAddons(agentId: string, addons: Addon[]) {
    const on = new Set(addons.filter((a) => a.enabled).map((a) => a.kind))
    const before = useAddons.getState().byAgent[agentId]
    if (before && before.size === on.size && [...on].every((kind) => before.has(kind))) return
    useAddons.setState((s) => ({ byAgent: { ...s.byAgent, [agentId]: on } }))
}

export async function loadAddons(agentIds: string[]) {
    await Promise.all(
        agentIds.map(async (id) => {
            try {
                setAddons(id, (await listIntegrations(id, 'addon')).items)
            } catch {
                /* an agent this person may not read is offered nothing */
            }
        })
    )
}
