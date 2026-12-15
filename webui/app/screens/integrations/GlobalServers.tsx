import { GlobalServerRow, IconButton, PanelHeader, Skeleton } from '@vizier/design'
import { useState } from 'react'
import { connectGlobalServer, type AgentGlobalServer, type AgentGlobalServers } from '../../api/endpoints/integrations'
import { globalServerRow, stateDetail } from '../../lib/integrations'
import { toast } from '../../stores/toasts'
import { useTurnedOffLabel } from './TurnedOff'

type Props = {
    agentId: string
    data?: AgentGlobalServers
    error?: Error
    onChanged: () => void
}

/** The servers set up for the whole install, each connected to this agent or not. */
export function GlobalServers({ agentId, data, error, onChanged }: Props) {
    const [saving, setSaving] = useState<string>()
    const turnedOff = useTurnedOffLabel('mcp')

    const connect = async (server: AgentGlobalServer, connected: boolean) => {
        setSaving(server.id)
        try {
            await connectGlobalServer(agentId, server.id, connected)
            onChanged()
        } catch (e) {
            toast.error(`${server.name} was not ${connected ? 'connected' : 'disconnected'}`, e instanceof Error ? e.message : undefined)
        } finally {
            setSaving(undefined)
        }
    }

    const items = data?.items ?? []
    const connected = items.filter((s) => s.connected).length

    return (
        <section aria-label="Global servers" className="flex flex-col gap-12">
            <PanelHeader title="Global servers" level={2} meta={items.length > 0 ? `${connected} of ${items.length} connected` : undefined} />
            {error && !data ? (
                <p role="alert" className="type-ui text-failed-text">
                    Couldn’t load the global servers. {error.message}
                </p>
            ) : !data ? (
                <Skeleton lines={3} />
            ) : items.length === 0 ? (
                <p className="type-ui text-muted">There are no global servers on this install.</p>
            ) : (
                <div className="flex flex-col divide-y divide-border rounded-xl border border-border bg-surface">
                    {items.map((server) => {
                        const { state, label } = globalServerRow(server)
                        const off = state === 'turned-off'
                        return (
                            <GlobalServerRow
                                key={server.id}
                                name={server.name}
                                description={server.description || 'No description'}
                                state={state}
                                stateLabel={off ? turnedOff : label}
                                detail={server.status ? stateDetail(server.status) : undefined}
                                tools={server.status?.state === 'running' ? (server.status.tools ?? undefined) : undefined}
                                connected={server.connected}
                                disabled={!data.can_manage || saving === server.id || (!server.connected && server.name_taken)}
                                onConnectedChange={(on) => void connect(server, on)}
                                action={
                                    off ? (
                                        data.can_manage && server.connected ? (
                                            <IconButton variant="ghost" size="sm" icon="close" aria-label={`Disconnect ${server.name}`} onClick={() => void connect(server, false)} />
                                        ) : (
                                            <span />
                                        )
                                    ) : undefined
                                }
                            />
                        )
                    })}
                </div>
            )}
        </section>
    )
}
