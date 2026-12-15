import { Button, Callout, IconButton, PanelHeader, ServerRow } from '@vizier/design'
import { useCallback, useEffect, useState } from 'react'
import { useParams } from 'react-router'
import {
    createIntegration,
    listAgentGlobalServers,
    removeIntegration,
    updateIntegration,
    type AgentGlobalServers,
    type IntegrationItem,
} from '../api/endpoints/integrations'
import { serverState, stateDetail } from '../lib/integrations'
import { usePagedList } from '../lib/usePagedList'
import { ActivityCard } from '../screens/integrations/ActivityCard'
import { GlobalServers } from '../screens/integrations/GlobalServers'
import { ServerForm } from '../screens/integrations/ServerForm'
import { useTurnedOffLabel } from '../screens/integrations/TurnedOff'
import { ConfirmDialog } from '../screens/shared/ConfirmDialog'
import { PagedTable } from '../screens/shared/PagedTable'
import { PageFrame } from '../screens/shared/PageFrame'
import { Panes } from '../screens/shared/Panes'
import { useAgents } from '../stores/agents'
import { toast } from '../stores/toasts'

const SORTS = [
    { value: 'name', label: 'Name' },
    { value: 'tools', label: 'Tools' },
]

const targetOf = (s: Record<string, unknown>) =>
    s.transport === 'http' ? String(s.uri ?? '') : [s.command, ...((s.args as string[] | undefined) ?? [])].filter(Boolean).join(' ')

export default function IntegrationsMcp() {
    const { agentId = '' } = useParams()
    const list = usePagedList<IntegrationItem>(`/agents/${agentId}/integrations?family=mcp`, { sort: 'name' })
    // The paged answer carries the permission with its items.
    const canManage = (list.data as { can_manage?: boolean } | null)?.can_manage ?? false
    const [editing, setEditing] = useState<IntegrationItem | 'new' | null>(null)
    const [deleting, setDeleting] = useState<IntegrationItem | null>(null)
    const [version, setVersion] = useState(0)
    const [global, setGlobal] = useState<AgentGlobalServers>()
    const [globalError, setGlobalError] = useState<Error>()
    const agentName = useAgents((s) => s.agents.find((a) => a.agent_id === agentId)?.name) ?? agentId
    const turnedOff = useTurnedOffLabel('mcp')
    // Until the server says otherwise, an agent may have servers of its own.
    const ownOn = global?.own_servers_on ?? true
    const canAdd = canManage && ownOn

    const loadGlobal = useCallback(async () => {
        try {
            setGlobal(await listAgentGlobalServers(agentId))
            setGlobalError(undefined)
        } catch (e) {
            setGlobalError(e instanceof Error ? e : new Error('Check that Vizier is running.'))
        }
    }, [agentId])
    useEffect(() => {
        setGlobal(undefined)
        void loadGlobal()
    }, [loadGlobal])

    // Connections come and go on their own: look again while the tab is visible.
    useEffect(() => {
        const id = setInterval(() => {
            if (document.visibilityState !== 'visible') return
            list.reload()
            void loadGlobal()
        }, 8000)
        return () => clearInterval(id)
    }, [list.reload, loadGlobal])
    const changed = () => {
        list.reload()
        void loadGlobal()
        setVersion((v) => v + 1)
    }

    const toggle = async (item: IntegrationItem, enabled: boolean) => {
        try {
            await updateIntegration(item.id, { enabled })
            changed()
        } catch (e) {
            toast.error('Couldn’t change the server', e instanceof Error ? e.message : undefined)
        }
    }

    return (
        <PageFrame
            fill
            title="MCP servers"
            meta="Each server’s tools appear to this agent as <server>_<tool> · a server that is down only drops its own tools"
            actions={
                canAdd ? (
                    <Button variant="primary" icon="plus" onClick={() => setEditing('new')}>
                        Add server
                    </Button>
                ) : undefined
            }
        >
            <Panes
                paneWidth={400}
                paneLabel={editing !== null ? 'Server' : 'Activity'}
                pane={
                    editing !== null ? (
                        <section className="flex flex-col gap-16">
                            <PanelHeader title={editing === 'new' ? 'Add MCP server' : `Edit ${editing.name}`} level={2} onClose={() => setEditing(null)} />
                            <ServerForm
                                key={editing === 'new' ? 'new' : editing.id}
                                item={editing === 'new' ? undefined : editing}
                                onCancel={() => setEditing(null)}
                                onDelete={editing !== 'new' ? () => (setDeleting(editing), setEditing(null)) : undefined}
                                onSave={async ({ name, settings, enabled }) => {
                                    if (editing === 'new') await createIntegration(agentId, { kind: 'mcp', name, settings, enabled })
                                    else await updateIntegration(editing.id, { name, settings, enabled })
                                    setEditing(null)
                                    changed()
                                }}
                            />
                        </section>
                    ) : (
                        <ActivityCard agentId={agentId} version={version} />
                    )
                }
            >
                <GlobalServers agentId={agentId} data={global} error={globalError} onChanged={changed} />
                <section aria-label={`${agentName}’s own servers`} className="flex flex-col gap-12">
                    <PanelHeader title={`${agentName}’s own servers`} level={2} />
                    {!ownOn && (
                        <Callout title="Only global servers are allowed on this install.">
                            {agentName}’s own servers are stopped and their setup is kept.
                        </Callout>
                    )}
                    <PagedTable<IntegrationItem>
                        label={`${agentName}’s own servers`}
                        searchLabel="Search servers"
                        list={list}
                        rowKey={(i) => i.id}
                        sorts={SORTS}
                        filters={[
                            { value: 'all', label: 'All' },
                            { value: 'down', label: 'Down' },
                            { value: 'disabled', label: 'Disabled' },
                        ]}
                        columns={[{ label: 'Server' }, { label: 'Status', width: 180 }, { label: 'Tools', width: 70 }, { label: 'On', width: 70, align: 'end' }]}
                        endAligned={[3]}
                        renderRow={(item) => (
                            <ServerRow
                                key={item.id}
                                name={item.name}
                                transport={item.settings.transport === 'http' ? 'remote' : 'local'}
                                target={targetOf(item.settings)}
                                state={serverState(item.status, item.enabled)}
                                stateLabel={item.status.state === 'turned_off' ? turnedOff : undefined}
                                detail={stateDetail(item.status)}
                                tools={item.status.state === 'running' ? (item.status.tools ?? undefined) : undefined}
                                enabled={item.enabled}
                                onEnabledChange={(on) => void toggle(item, on)}
                                onSelect={item.can_edit && ownOn ? () => setEditing(item) : undefined}
                                action={
                                    ownOn ? undefined : item.can_edit ? (
                                        <IconButton variant="ghost" size="sm" icon="trash" aria-label={`Remove ${item.name}`} onClick={() => setDeleting(item)} />
                                    ) : (
                                        <span />
                                    )
                                }
                            />
                        )}
                        empty={{
                            icon: 'mcp',
                            title: 'This agent has no servers of its own',
                            message: ownOn ? 'An MCP server gives the agent more tools: files, databases, other services.' : undefined,
                            action: canAdd ? (
                                <Button variant="primary" icon="plus" onClick={() => setEditing('new')}>
                                    Add server
                                </Button>
                            ) : undefined,
                        }}
                    />
                </section>
            </Panes>

            <ConfirmDialog
                open={deleting !== null}
                title={`${deleting?.legacy_linked ? 'Unlink' : 'Delete'} ${deleting?.name ?? 'server'}?`}
                message="The agent loses this server’s tools from the next turn."
                confirmLabel={deleting?.legacy_linked ? 'Unlink' : 'Delete server'}
                onConfirm={async () => {
                    const target = deleting
                    setDeleting(null)
                    if (!target) return
                    try {
                        await removeIntegration(agentId, target.id)
                        changed()
                    } catch (e) {
                        toast.error('Couldn’t remove the server', e instanceof Error ? e.message : undefined)
                    }
                }}
                onCancel={() => setDeleting(null)}
            />
        </PageFrame>
    )
}
