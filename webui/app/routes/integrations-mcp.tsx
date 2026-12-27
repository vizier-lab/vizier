import { Button, EntryRow, MenuItem, MoreMenu, Skeleton, Switch } from '@vizier/design'
import { useCallback, useEffect, useState } from 'react'
import { useParams } from 'react-router'
import { createIntegration, listAgentGlobalServers, removeIntegration, updateIntegration, type AgentGlobalServers, type IntegrationItem } from '../api/endpoints/integrations'
import { mcpCategory, serverStanding, serverState, serversByTrouble, stateDetail } from '../lib/integrations'
import { useIntegrationList } from '../lib/useIntegrationList'
import { GlobalServers } from '../screens/integrations/GlobalServers'
import { IntegrationChanges } from '../screens/integrations/IntegrationChanges'
import { ServerDialog } from '../screens/integrations/ServerForm'
import { AgentSecretsProvider } from '../screens/secrets/SecretsProvider'
import { TurnedOffNote } from '../screens/integrations/TurnedOff'
import { ConfirmDialog } from '../screens/shared/ConfirmDialog'
import { FindBar, NothingMatched, PageEmpty, PagedGroup, Section, Sections, hit, needsSearch, useListView } from '../screens/shared/Entries'
import { ConnectionsFrame } from '../screens/integrations/ConnectionsFrame'
import { useAgents } from '../stores/agents'
import { toast } from '../stores/toasts'

const targetOf = (s: Record<string, unknown>) =>
    s.transport === 'http' ? String(s.uri ?? '') : [s.command, ...((s.args as string[] | undefined) ?? [])].filter(Boolean).join(' ')

/** The MCP servers an agent uses: the install's, and its own, which open in a popup to change. The ones that are down come first. */
export default function IntegrationsMcp() {
    const { agentId = '' } = useParams()
    const { data, error, reload } = useIntegrationList(agentId, 'mcp')
    const view = useListView()
    const agentName = useAgents((s) => s.agents.find((a) => a.agent_id === agentId)?.name) ?? agentId
    const [global, setGlobal] = useState<AgentGlobalServers>()
    const [globalError, setGlobalError] = useState<Error>()
    const [editing, setEditing] = useState<IntegrationItem | 'new' | null>(null)
    const [changes, setChanges] = useState(false)
    const [deleting, setDeleting] = useState<IntegrationItem | null>(null)

    const loadGlobal = useCallback(async () => {
        try {
            setGlobal(await listAgentGlobalServers(agentId))
            setGlobalError(undefined)
        } catch (e) {
            setGlobalError(e instanceof Error ? e : new Error('Check that Vizier is running.'))
        }
    }, [agentId])
    // Connections come and go on their own: look again while the tab is visible.
    useEffect(() => {
        setGlobal(undefined)
        setGlobalError(undefined)
        void loadGlobal()
        const id = setInterval(() => document.visibilityState === 'visible' && void loadGlobal(), 8000)
        return () => clearInterval(id)
    }, [loadGlobal])

    // Until the server says otherwise, an agent may have servers of its own.
    const ownOn = global?.own_servers_on ?? true

    const change = async (what: Promise<unknown>, failure: string) => {
        try {
            await what
            // A server of its own can take or free the name of a global one.
            await Promise.all([reload(), loadGlobal()])
        } catch (e) {
            toast.error(failure, e instanceof Error ? e.message : undefined)
        }
    }

    const row = (item: IntegrationItem) => {
        const state = serverState(item.status, item.enabled)
        const off = !ownOn || state === 'turned-off'
        const { fact, tone } = serverStanding(off ? 'turned-off' : state, item.status)
        return (
            <EntryRow
                key={item.id}
                mono
                name={item.name}
                // What is wrong, for a server that is down; where it is, for someone who cannot open it.
                detail={(!off && item.enabled && stateDetail(item.status)) || (item.can_edit ? undefined : targetOf(item.settings))}
                fact={fact}
                tone={tone}
                off={off || !item.enabled}
                onSelect={item.can_edit ? () => setEditing(item) : undefined}
                action={!off && <Switch checked={item.enabled} disabled={!item.can_edit} aria-label={`${item.name} on`} onCheckedChange={(enabled) => void change(updateIntegration(item.id, { enabled }), 'Couldn’t change the server')} />}
            />
        )
    }

    const open = editing === 'new' ? null : editing
    const openOff = !!open && (!ownOn || open.status.state === 'turned_off')

    const items = serversByTrouble(data?.items ?? [])
    const shared = global?.items ?? []
    const total = items.length + shared.length
    const add = data?.can_manage && ownOn && (
        <Button variant="primary" icon="plus" onClick={() => setEditing('new')}>
            Add server
        </Button>
    )
    const own = items.filter((i) => hit(view.q, i.name, targetOf(i.settings)))
    const sharedHits = shared.filter((s) => hit(view.q, s.name, s.description))
    const list = <PagedGroup label={`${agentName}’s own servers`} items={own} render={row} page={view.page} onPage={view.setPage} />

    return (
        <ConnectionsFrame
            tab="mcp"
            actions={
                total > 0 && (
                    <>
                        {add}
                        <MoreMenu label="More for MCP servers">
                            <MenuItem label="Recent changes" onClick={() => setChanges(true)} />
                        </MoreMenu>
                    </>
                )
            }
        >
            {error && !data ? (
                <PageEmpty kind="error" title="Couldn’t load the servers" message={error.message} />
            ) : !data || (!global && !globalError) ? (
                <Skeleton variant="sections" />
            ) : total === 0 && !globalError ? (
                <PageEmpty
                    kind="empty"
                    icon="mcp"
                    title="No MCP servers"
                    message={ownOn ? 'An MCP server gives the agent more tools: files, databases, other services.' : 'Only global servers are allowed on this install, and there are none yet.'}
                    action={add}
                />
            ) : (
                <>
                    {(needsSearch(total) || view.q) && <FindBar label="Search servers" value={view.q} onValueChange={view.setQ} />}
                    {globalError && !global && <p role="alert" className="pb-16 type-ui text-failed-text">Couldn’t load the global servers. {globalError.message}</p>}
                    {shared.length === 0 && ownOn ? (
                        items.length > 0 && list
                    ) : view.q && own.length + sharedHits.length === 0 ? (
                        <NothingMatched />
                    ) : (
                        <Sections>
                            {sharedHits.length > 0 && (
                                <Section title="Global servers" description="Set up for every agent. Switch on the ones this agent uses.">
                                    <GlobalServers agentId={agentId} servers={sharedHits} canManage={!!global?.can_manage} onChanged={() => void Promise.all([reload(), loadGlobal()])} />
                                </Section>
                            )}
                            {(own.length > 0 || !view.q) && (
                                <Section
                                    title={`${agentName}’s own`}
                                    description={ownOn ? undefined : 'Only global servers are allowed on this install. These are stopped and their setup is kept.'}
                                >
                                    {own.length > 0 ? list : <p className="type-ui text-muted">{agentName} has no servers of its own.</p>}
                                </Section>
                            )}
                        </Sections>
                    )}
                </>
            )}

            <AgentSecretsProvider agentId={agentId}>
                <ServerDialog
                    editing={editing}
                    onClose={() => setEditing(null)}
                    failure={open?.enabled ? stateDetail(open.status) : undefined}
                    note={openOff && <TurnedOffNote page="mcp" />}
                    removeLabel={open?.legacy_linked ? 'Unlink server' : 'Delete server'}
                    onRemove={() => setDeleting(open)}
                    onSave={async ({ name, settings }) => {
                        if (open) await updateIntegration(open.id, { name, settings })
                        else await createIntegration(agentId, { kind: 'mcp', name, settings, enabled: true })
                        setEditing(null)
                        await Promise.all([reload(), loadGlobal()])
                    }}
                />
            </AgentSecretsProvider>
            <IntegrationChanges agentId={agentId} open={changes} onClose={() => setChanges(false)} />
            <ConfirmDialog
                open={deleting !== null}
                title={`${deleting?.legacy_linked ? 'Unlink' : 'Delete'} ${deleting?.name ?? 'server'}?`}
                message="The agent loses this server’s tools from the next turn."
                confirmLabel={deleting?.legacy_linked ? 'Unlink' : 'Delete server'}
                onConfirm={() => {
                    const target = deleting
                    setDeleting(null)
                    setEditing(null)
                    if (target) void change(removeIntegration(agentId, target.id), 'Couldn’t remove the server')
                }}
                onCancel={() => setDeleting(null)}
            />
        </ConnectionsFrame>
    )
}
