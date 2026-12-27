import { EntryRow, IconButton, Switch } from '@vizier/design'
import { useState } from 'react'
import { connectGlobalServer, type AgentGlobalServer } from '../../api/endpoints/integrations'
import { globalServerRow, serverStanding, stateDetail } from '../../lib/integrations'
import { Group } from '../shared/Entries'
import { toast } from '../../stores/toasts'
import { useTurnedOffLabel } from './TurnedOff'

type Props = {
    agentId: string
    servers: AgentGlobalServer[]
    canManage: boolean
    onChanged: () => void
}

/** The servers set up for the whole install, each connected to this agent or not. Never where one is. */
export function GlobalServers({ agentId, servers, canManage, onChanged }: Props) {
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

    const row = (server: AgentGlobalServer) => {
        const { state, label } = globalServerRow(server)
        const off = state === 'turned-off'
        const required = server.availability === 'required'
        const { fact, tone } = serverStanding(state, server.status)
        const detail = server.status ? stateDetail(server.status) : undefined
        const action = required ? undefined : !off ? (
            <Switch
                checked={server.connected}
                disabled={!canManage || saving === server.id || (!server.connected && server.name_taken)}
                aria-label={`Connect ${server.name}`}
                onCheckedChange={(on) => void connect(server, on)}
            />
        ) : canManage && server.connected ? (
            <IconButton variant="ghost" size="sm" icon="close" aria-label={`Disconnect ${server.name}`} onClick={() => void connect(server, false)} />
        ) : undefined
        return (
            <EntryRow
                key={server.id}
                mono
                name={server.name}
                // What is wrong says more than what it is for, until it answers again.
                detail={(tone === 'failed' && detail) || server.description || undefined}
                fact={off ? (turnedOff ?? fact) : (label ?? (required ? (tone === 'failed' ? `Required, ${fact.toLowerCase()}` : 'Required') : fact))}
                tone={label ? undefined : tone}
                off={!server.connected || off}
                action={action}
            />
        )
    }

    return <Group label="Global servers" items={servers} render={row} />
}
