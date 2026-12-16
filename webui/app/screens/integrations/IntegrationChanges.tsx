import { useCallback } from 'react'
import { integrationEvents } from '../../api/endpoints/integrations'
import { eventText } from '../../lib/integrations'
import { ChangeLog } from '../shared/ChangeLog'
import { Changes } from '../shared/Entries'

/** Who changed which of an agent's channels, addons and servers. It never says the values. */
export function IntegrationChanges({ agentId, open, onClose }: { agentId: string; open: boolean; onClose: () => void }) {
    const load = useCallback(
        async (before?: string) => {
            const page = await integrationEvents(agentId, before)
            return { items: page.items.map((e) => ({ id: e.id, actor: e.actor_name, at: e.at, text: eventText(e) })), next: page.next }
        },
        [agentId]
    )
    return (
        <Changes open={open} onClose={onClose} title="Recent changes">
            <ChangeLog load={load} empty="Nothing has changed yet. Every change to this agent’s channels, addons and MCP servers is listed here, with who made it." />
        </Changes>
    )
}
