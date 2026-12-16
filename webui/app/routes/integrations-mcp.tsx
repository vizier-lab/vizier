import { Button, EntryRow, MenuItem, MoreMenu, Skeleton, Switch } from '@vizier/design'
import { useCallback, useEffect, useState } from 'react'
import { useParams } from 'react-router'
import { createIntegration, listAgentGlobalServers, removeIntegration, updateIntegration, type AgentGlobalServers, type IntegrationItem } from '../api/endpoints/integrations'
import { mcpCategory, serverStanding, serverState, serversByTrouble, stateDetail } from '../lib/integrations'
import { useIntegrationList } from '../lib/useIntegrationList'
import { GlobalServers } from '../screens/integrations/GlobalServers'
import { InlineForm, RemoveLink } from '../screens/integrations/InlineForm'
import { IntegrationChanges } from '../screens/integrations/IntegrationChanges'
import { ServerFields, useServerDraft } from '../screens/integrations/ServerForm'
import { TurnedOffNote } from '../screens/integrations/TurnedOff'
import { ConfirmDialog } from '../screens/shared/ConfirmDialog'
import { FindBar, NothingMatched, PageEmpty, PagedGroup, Section, Sections, hit, needsSearch, useListView } from '../screens/shared/Entries'
import { PageFrame } from '../screens/shared/PageFrame'
import { useAgents } from '../stores/agents'
import { toast } from '../stores/toasts'

const targetOf = (s: Record<string, unknown>) =>
    s.transport === 'http' ? String(s.uri ?? '') : [s.command, ...((s.args as string[] | undefined) ?? [])].filter(Boolean).join(' ')

/** The MCP servers an agent uses: the install's, and its own, which open to change. The ones that are down come first. */
export default function IntegrationsMcp() {
    const { agentId = '' } = useParams()
    const { data, error, reload } = useIntegrationList(agentId, 'mcp')
    const view = useListView()
    const agentName = useAgents((s) => s.agents.find((a) => a.agent_id === agentId)?.name) ?? agentId
    const [global, setGlobal] = useState<AgentGlobalServers>()
    const [globalError, setGlobalError] = useState<Error>()
    const [adding, setAdding] = useState(false)
    const [changes, setChanges] = useState(false)
    const [deleting, setDeleting] = useState<IntegrationItem | null>(null)
    // Counted per server, so a saved form starts again from what the server kept.
    const [saves, setSaves] = useState<Record<string, number>>({})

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
        const detail = stateDetail(item.status)
        return (
            <EntryRow
                key={item.id}
                mono
                name={item.name}
                fact={fact}
                tone={tone}
                off={off || !item.enabled}
                action={!off && <Switch checked={item.enabled} disabled={!item.can_edit} aria-label={`${item.name} on`} onCheckedChange={(enabled) => void change(updateIntegration(item.id, { enabled }), 'Couldn’t change the server')} />}
            >
                {off && <TurnedOffNote page="mcp" />}
                {!off && item.enabled && detail && <p className="type-ui break-words text-failed-text">{detail}</p>}
                {off && item.can_edit ? (
                    <div className="flex">
                        <RemoveLink onClick={() => setDeleting(item)}>{item.legacy_linked ? 'Unlink server' : 'Delete server'}</RemoveLink>
                    </div>
                ) : item.can_edit ? (
                    <OwnServerForm
                        key={saves[item.id] ?? 0}
                        item={item}
                        onDelete={() => setDeleting(item)}
                        onSave={async (name, settings) => {
                            await updateIntegration(item.id, { name, settings })
                            await Promise.all([reload(), loadGlobal()])
                            setSaves((s) => ({ ...s, [item.id]: (s[item.id] ?? 0) + 1 }))
                            toast.success(`${name} saved`)
                        }}
                    />
                ) : (
                    <p className="type-mono-sm break-words text-muted">{targetOf(item.settings)}</p>
                )}
            </EntryRow>
        )
    }

    const items = serversByTrouble(data?.items ?? [])
    const shared = global?.items ?? []
    const total = items.length + shared.length
    const add = data?.can_manage && ownOn && !adding && (
        <Button variant="primary" icon="plus" onClick={() => setAdding(true)}>
            Add server
        </Button>
    )
    const own = items.filter((i) => hit(view.q, i.name, targetOf(i.settings)))
    const sharedHits = shared.filter((s) => hit(view.q, s.name, s.description))
    const list = <PagedGroup label={`${agentName}’s own servers`} items={own} render={row} page={view.page} onPage={view.setPage} />

    return (
        <PageFrame
            title="MCP servers"
            width="column"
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
                <Skeleton lines={4} />
            ) : total === 0 && !adding && !globalError ? (
                <PageEmpty
                    kind="empty"
                    icon="mcp"
                    title="No MCP servers"
                    message={ownOn ? 'An MCP server gives the agent more tools: files, databases, other services.' : 'Only global servers are allowed on this install, and there are none yet.'}
                    action={add}
                />
            ) : (
                <>
                    {adding && (
                        <div className="pb-24">
                            <Sections>
                                <Section title="New server" description="Its tools join the agent’s own.">
                                    <OwnServerForm
                                        onCancel={() => setAdding(false)}
                                        onSave={async (name, settings) => {
                                            await createIntegration(agentId, { kind: 'mcp', name, settings, enabled: true })
                                            setAdding(false)
                                            await Promise.all([reload(), loadGlobal()])
                                        }}
                                    />
                                </Section>
                            </Sections>
                        </div>
                    )}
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

            <IntegrationChanges agentId={agentId} open={changes} onClose={() => setChanges(false)} />
            <ConfirmDialog
                open={deleting !== null}
                title={`${deleting?.legacy_linked ? 'Unlink' : 'Delete'} ${deleting?.name ?? 'server'}?`}
                message="The agent loses this server’s tools from the next turn."
                confirmLabel={deleting?.legacy_linked ? 'Unlink' : 'Delete server'}
                onConfirm={() => {
                    const target = deleting
                    setDeleting(null)
                    if (target) void change(removeIntegration(agentId, target.id), 'Couldn’t remove the server')
                }}
                onCancel={() => setDeleting(null)}
            />
        </PageFrame>
    )
}

type FormProps = {
    item?: IntegrationItem
    onSave: (name: string, settings: Record<string, unknown>) => Promise<void>
    onCancel?: () => void
    onDelete?: () => void
}

/** A server of the agent's own, under its row or at the top of the page when it is new. */
function OwnServerForm({ item, onSave, onCancel, onDelete }: FormProps) {
    const { draft, change, settings, ready } = useServerDraft(item, 'http')
    const name = draft.name.trim()
    const category = mcpCategory(name)
    return (
        <InlineForm
            submit={item ? 'Save' : 'Add server'}
            ready={ready}
            onSave={() => onSave(name, settings)}
            onCancel={onCancel}
            end={onDelete && <RemoveLink onClick={onDelete}>{item?.legacy_linked ? 'Unlink server' : 'Delete server'}</RemoveLink>}
        >
            {(problem) => (
                <>
                    <ServerFields
                        draft={draft}
                        change={change}
                        nameHelp={category !== name ? `Its tools are listed under ${category}, because ${name} is already a group of tools.` : undefined}
                        fixedType={!!item}
                        foldSecrets
                        autoFocus={!item}
                    />
                    {problem && <p role="alert" className="type-small text-failed-text">{problem}</p>}
                </>
            )}
        </InlineForm>
    )
}
