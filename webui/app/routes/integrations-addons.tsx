import { AddonTile, Button, Callout, EmptyState, Notice, PanelHeader, SearchField, Skeleton, Status, Switch } from '@vizier/design'
import { useEffect, useMemo, useRef, useState } from 'react'
import { useParams } from 'react-router'
import {
    createIntegration,
    integrationKinds,
    listIntegrations,
    removeIntegration,
    startOAuth,
    updateIntegration,
    type IntegrationItem,
    type Kind,
} from '../api/endpoints/integrations'
import { isDesktop, transport } from '../api/transport'
import { mayAddAddon, offeredAddons, usePermissions } from '../lib/access'
import { setBrowserAddon, WEB_BROWSER_ADDON } from '../lib/clientTools/browser'
import { attentionMessage, attentionReason, cardState, hasGrant, stateDetail } from '../lib/integrations'
import { openAuthorizeWindow, pollOAuthIntegration } from '../lib/oauth'
import { useIntegrationList } from '../lib/useIntegrationList'
import { ActivityCard } from '../screens/integrations/ActivityCard'
import { AddonDialog } from '../screens/integrations/AddonForm'
import { AddonWarning } from '../screens/integrations/AddonWarning'
import { SelfManagementCard } from '../screens/integrations/SelfManagementCard'
import { ConfirmDialog } from '../screens/shared/ConfirmDialog'
import { PageFrame } from '../screens/shared/PageFrame'
import { Panes } from '../screens/shared/Panes'
import { useAgents } from '../stores/agents'
import { toast } from '../stores/toasts'

export default function IntegrationsAddons() {
    const { agentId = '' } = useParams()
    const { data, error, reload, version } = useIntegrationList(agentId, 'addon')
    const permissions = usePermissions()
    const agentName = useAgents((s) => s.agents.find((a) => a.agent_id === agentId)?.name) ?? agentId
    const [kinds, setKinds] = useState<Kind[]>()
    const [query, setQuery] = useState('')
    const [installing, setInstalling] = useState<Kind | null>(null)
    const [warning, setWarning] = useState<Kind | null>(null)
    const [adding, setAdding] = useState<string>()
    const [managing, setManaging] = useState<IntegrationItem | null>(null)
    const [removing, setRemoving] = useState<IntegrationItem | null>(null)
    const [forgetting, setForgetting] = useState(false)
    const [connecting, setConnecting] = useState<string>()
    const alive = useRef(true)

    useEffect(() => {
        alive.current = true
        return () => {
            alive.current = false
        }
    }, [])

    useEffect(() => {
        integrationKinds('addon').then(setKinds, () => setKinds([]))
    }, [])

    // So the next message offers the browser, or stops offering it.
    useEffect(() => {
        if (isDesktop && data) setBrowserAddon(agentId, data.items)
    }, [agentId, data])

    const forgetSignins = async () => {
        try {
            await transport.desktop?.browser.forgetSignins(agentId)
            toast.success('Sign-ins forgotten')
        } catch (e) {
            toast.error('The sign-ins were not forgotten', String(e))
        }
    }

    const q = query.trim().toLowerCase()
    const matches = (name: string, description: string) => !q || name.toLowerCase().includes(q) || description.toLowerCase().includes(q)
    const kindOf = (id: string) => kinds?.find((k) => k.id === id)
    const installed = (data?.items ?? []).filter((i) => matches(kindOf(i.kind)?.name ?? i.name, kindOf(i.kind)?.description ?? ''))
    const available = useMemo(
        () => offeredAddons(kinds ?? [], (data?.items ?? []).map((i) => i.kind), permissions).filter((k) => matches(k.name, k.description)),
        [kinds, data, permissions, q]
    )

    const connect = async (target: IntegrationItem) => {
        setConnecting(target.id)
        try {
            await openAuthorizeWindow(() => startOAuth(agentId, target.id))
            const settled = await pollOAuthIntegration(
                async () => {
                    const page = await listIntegrations(agentId, 'addon')
                    return page.items.find((entry) => entry.id === target.id)
                },
                { stopped: () => !alive.current }
            )
            if (!alive.current) return
            await reload()
            if (settled?.status.state === 'running') toast.success('Account connected')
            else if (settled) toast.error('The addon still needs attention', attentionMessage(attentionReason(settled)))
            else toast.error('Still waiting for sign-in', 'Finish in the browser window, then press Connect again.')
        } catch (e) {
            toast.error('Couldn’t connect the addon', e instanceof Error ? e.message : undefined)
        } finally {
            if (alive.current) setConnecting(undefined)
        }
    }

    const change = async (what: Promise<unknown>, failure: string) => {
        try {
            await what
            await reload()
        } catch (e) {
            toast.error(failure, e instanceof Error ? e.message : undefined)
        }
    }

    // Nothing to ask: add it on the spot. Anything with settings opens its form.
    const add = (k: Kind) => {
        if (k.fields.length > 0) return setInstalling(k)
        setAdding(k.id)
        void change(createIntegration(agentId, { kind: k.id, name: k.name, settings: {} }), 'Couldn’t add the addon').finally(() => setAdding(undefined))
    }

    return (
        <PageFrame
            fill
            title="Addons"
            meta="Tools this agent can use, installed like apps"
            actions={<SearchField aria-label="Search addons" placeholder="Search addons" value={query} onValueChange={setQuery} className="w-full sm:w-260" />}
        >
            <Panes
                paneLabel="Activity"
                pane={
                    <div className="flex flex-col gap-24">
                        <ActivityCard agentId={agentId} version={version} />
                        <SelfManagementCard agentId={agentId} />
                    </div>
                }
            >
                {error ? (
                    <EmptyState kind="error" title="Couldn’t load addons" message={error.message} />
                ) : !data || !kinds ? (
                    <div className="grid grid-cols-1 gap-12 md:grid-cols-2 2xl:grid-cols-3">
                        <Skeleton className="h-156" />
                        <Skeleton className="h-156" />
                        <Skeleton className="h-156" />
                    </div>
                ) : (
                    <div className="flex flex-col gap-32">
                        {installed.length > 0 && (
                            <section aria-label="Installed" className="flex flex-col gap-12">
                                <PanelHeader title="Installed" meta={`${installed.length} on this agent`} level={2} />
                                <div className="grid grid-cols-1 gap-12 md:grid-cols-2 2xl:grid-cols-3">
                                    {installed.map((item) => {
                                        const kind = kindOf(item.kind)
                                        const state = cardState(item.status, item.enabled)
                                        const detail = stateDetail(item.status)
                                        const attention = attentionReason(item)
                                        const account = typeof item.settings.account === 'string' && item.settings.account.trim() ? item.settings.account : undefined
                                        const connected = hasGrant(item.settings)
                                        // Someone who may not add it can still turn it off or take it away.
                                        const blocked = !mayAddAddon(kind, permissions)
                                        const canConnect = Boolean(kind?.oauth && item.can_edit && !blocked)
                                        return (
                                            <AddonTile
                                                key={item.id}
                                                kind={item.kind}
                                                name={kind?.name ?? item.name}
                                                description={kind?.description ?? 'An addon on this agent.'}
                                                badge={
                                                    <span className="ml-auto flex shrink-0 items-center gap-6">
                                                        <Status state={state} label={state === 'reading' ? 'Active' : undefined} font="sans" />
                                                    </span>
                                                }
                                            >
                                                {state === 'failed' && detail && <p className="mr-auto type-small text-failed-text">{detail}</p>}
                                                {state === 'needs_attention' && attention && (
                                                    <div className="w-full">
                                                        <Notice tone="retrying" icon="alert" title="Needs attention">
                                                            {attentionMessage(attention)}
                                                        </Notice>
                                                    </div>
                                                )}
                                                {kind?.oauth && account && (
                                                    <span className="w-full type-small text-muted">
                                                        Connected as <span className="type-mono-sm text-soft">{account}</span>
                                                    </span>
                                                )}
                                                <span className="flex items-center gap-8 type-ui text-muted">
                                                    <Switch
                                                        checked={item.enabled}
                                                        disabled={!item.can_edit || (blocked && !item.enabled)}
                                                        aria-label={`${kind?.name ?? item.name} enabled`}
                                                        onCheckedChange={(enabled) => void change(updateIntegration(item.id, { enabled }), 'Couldn’t change the addon')}
                                                    />
                                                    {item.enabled ? 'On' : 'Off'}
                                                </span>
                                                <span className="flex items-center gap-8">
                                                    {canConnect && (attention || !connected || state === 'failed') && (
                                                        <Button
                                                            size="sm"
                                                            variant={attention || !connected ? 'primary' : 'secondary'}
                                                            icon="link"
                                                            loading={connecting === item.id}
                                                            onClick={() => void connect(item)}
                                                        >
                                                            Connect
                                                        </Button>
                                                    )}
                                                    {item.can_edit &&
                                                        (blocked ? (
                                                            <Button size="sm" variant="ghost" icon="trash" onClick={() => setRemoving(item)}>
                                                                Remove
                                                            </Button>
                                                        ) : (
                                                            <Button size="sm" variant="ghost" icon="settings" onClick={() => setManaging(item)}>
                                                                Manage
                                                            </Button>
                                                        ))}
                                                </span>
                                            </AddonTile>
                                        )
                                    })}
                                </div>
                            </section>
                        )}

                        {available.length > 0 && (
                            <section aria-label="Available" className="flex flex-col gap-12">
                                <PanelHeader title="Available" meta={`${available.length} to add`} level={2} />
                                <div className="grid grid-cols-1 gap-12 md:grid-cols-2 2xl:grid-cols-3">
                                    {available.map((k) => (
                                        <AddonTile key={k.id} kind={k.id} name={k.name} description={k.description}>
                                            <span className="type-small text-faint">{k.fields.some((f) => f.required) ? 'Needs setup' : 'Ready to add'}</span>
                                            {data.can_manage && (
                                                <Button size="sm" icon="plus" loading={adding === k.id} onClick={() => (k.warning ? setWarning(k) : add(k))}>
                                                    Add
                                                </Button>
                                            )}
                                        </AddonTile>
                                    ))}
                                </div>
                            </section>
                        )}

                        {installed.length === 0 && available.length === 0 && <EmptyState kind="no-results" title="No addon matches" message="Try a different search." />}

                        {available.length === 0 && (
                            <Callout title="That’s every addon in this version.">New addons ship with Vizier releases. For anything else, connect an MCP server.</Callout>
                        )}
                    </div>
                )}
            </Panes>

            <AddonWarning
                kind={warning}
                agentName={agentName}
                onAdd={(kind) => {
                    setWarning(null)
                    add(kind)
                }}
                onClose={() => setWarning(null)}
            />

            <AddonDialog
                kind={installing}
                mode="install"
                agentId={agentId}
                onClose={() => setInstalling(null)}
                onRefresh={reload}
                onSave={async (kind, settings) => {
                    await createIntegration(agentId, { kind: kind.id, name: kind.name, settings })
                    setInstalling(null)
                    await reload()
                }}
            />

            <AddonDialog
                kind={managing ? kindOf(managing.kind) ?? null : null}
                mode="manage"
                item={managing ?? undefined}
                agentId={agentId}
                onRefresh={reload}
                onClose={() => setManaging(null)}
                onRemove={() => {
                    const target = managing
                    setManaging(null)
                    if (target) setRemoving(target)
                }}
                onForgetSignins={() => {
                    setManaging(null)
                    setForgetting(true)
                }}
                onSave={async (_kind, settings) => {
                    if (!managing) return
                    await updateIntegration(managing.id, { settings })
                    setManaging(null)
                    await reload()
                }}
            />

            <ConfirmDialog
                open={removing !== null}
                title={`Remove ${kindOf(removing?.kind ?? '')?.name ?? 'addon'}?`}
                message={
                    isDesktop && removing?.kind === WEB_BROWSER_ADDON
                        ? 'The agent loses its tools from the next turn, and its browser is signed out of every site.'
                        : 'The agent loses its tools from the next turn. Its settings are forgotten.'
                }
                confirmLabel="Remove addon"
                onConfirm={() => {
                    const target = removing
                    setRemoving(null)
                    if (!target) return
                    void change(
                        removeIntegration(agentId, target.id).then(() => (target.kind === WEB_BROWSER_ADDON ? forgetSignins() : undefined)),
                        'Couldn’t remove the addon'
                    )
                }}
                onCancel={() => setRemoving(null)}
            />

            <ConfirmDialog
                open={forgetting}
                title="Forget sign-ins?"
                message="This closes the agent’s open browsers and signs it out of every site. It cannot be undone."
                confirmLabel="Forget sign-ins"
                onConfirm={() => {
                    setForgetting(false)
                    void forgetSignins()
                }}
                onCancel={() => setForgetting(false)}
            />
        </PageFrame>
    )
}
