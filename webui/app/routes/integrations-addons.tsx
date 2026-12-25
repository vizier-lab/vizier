import { AddonCatalogue, Button, EntryList, EntryRow, IntegrationLogo, MenuItem, MoreMenu, Skeleton, Switch, TextLink } from '@vizier/design'
import { useEffect, useState } from 'react'
import { useParams } from 'react-router'
import {
    createIntegration,
    integrationKinds,
    removeIntegration,
    updateIntegration,
    type IntegrationItem,
    type Kind,
} from '../api/endpoints/integrations'
import { isDesktop, transport } from '../api/transport'
import { mayAddAddon, offeredAddons, usePermissions } from '../lib/access'
import { setAddons } from '../lib/clientTools/addons'
import { WEB_BROWSER_ADDON } from '../lib/clientTools/browser'
import { cardState, stateDetail } from '../lib/integrations'
import { useIntegrationList } from '../lib/useIntegrationList'
import { AddonDialog, AddonForm } from '../screens/integrations/AddonForm'
import { AgentSecretsProvider } from '../screens/secrets/SecretsProvider'
import { AddonWarning } from '../screens/integrations/AddonWarning'
import { RemoveLink } from '../screens/integrations/InlineForm'
import { IntegrationChanges } from '../screens/integrations/IntegrationChanges'
import { SelfManagementFold } from '../screens/integrations/SelfManagementCard'
import { TurnedOffNote } from '../screens/integrations/TurnedOff'
import { ConfirmDialog } from '../screens/shared/ConfirmDialog'
import { PageEmpty, useGo } from '../screens/shared/Entries'
import { ConnectionsFrame } from '../screens/integrations/ConnectionsFrame'
import { useAgents } from '../stores/agents'
import { toast } from '../stores/toasts'

/** The agent's addons: one row each, which opens to set it up. Adding one picks from the rest. */
export default function IntegrationsAddons() {
    const { agentId = '' } = useParams()
    const { data, error, reload } = useIntegrationList(agentId, 'addon')
    const permissions = usePermissions()
    const agentName = useAgents((s) => s.agents.find((a) => a.agent_id === agentId)?.name) ?? agentId
    const [kinds, setKinds] = useState<Kind[]>()
    const go = useGo()
    const [open, setOpen] = useState<Record<string, boolean>>({})
    const [choosing, setChoosing] = useState(false)
    const [changes, setChanges] = useState(false)
    // Counted per addon, so a saved form starts again from what the server kept.
    const [saves, setSaves] = useState<Record<string, number>>({})
    const [installing, setInstalling] = useState<Kind | null>(null)
    const [warning, setWarning] = useState<Kind | null>(null)
    const [removing, setRemoving] = useState<IntegrationItem | null>(null)
    const [forgetting, setForgetting] = useState(false)

    useEffect(() => {
        integrationKinds('addon').then(setKinds, () => setKinds([]))
    }, [])

    // So the next message offers the browser or the computer, or stops offering it.
    useEffect(() => {
        if (isDesktop && data) setAddons(agentId, data.items)
    }, [agentId, data])

    const forgetSignins = async () => {
        try {
            await transport.desktop?.browser.forgetSignins(agentId)
            toast.success('Sign-ins forgotten')
        } catch (e) {
            toast.error('The sign-ins were not forgotten', String(e))
        }
    }

    const kindOf = (id: string) => kinds?.find((k) => k.id === id)
    const nameOf = (item: IntegrationItem) => kindOf(item.kind)?.name ?? item.name
    const available = offeredAddons(kinds ?? [], (data?.items ?? []).map((i) => i.kind), permissions)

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
        void change(createIntegration(agentId, { kind: k.id, name: k.name, settings: {} }), 'Couldn’t add the addon')
    }

    const row = (item: IntegrationItem) => {
        const kind = kindOf(item.kind)
        const name = nameOf(item)
        const state = cardState(item.status, item.enabled)
        const wrong = state === 'failed' ? (stateDetail(item.status) ?? 'It isn’t working.') : undefined
        // Someone who may not add it can still turn it off or take it away.
        const off = state === 'turned-off'
        const blocked = off || !mayAddAddon(kind, permissions)
        return (
            <EntryRow
                key={item.id}
                lead={<IntegrationLogo kind={item.kind} size={24} />}
                name={name}
                // Open, the same words are whole underneath.
                detail={open[item.id] ? undefined : kind?.description}
                open={!!open[item.id]}
                onOpenChange={(o) => setOpen((s) => ({ ...s, [item.id]: o }))}
                fact={off ? 'Turned off by an admin' : wrong ? 'Not working' : undefined}
                tone={wrong ? 'failed' : undefined}
                off={off || !item.enabled}
                action={
                    !off && <Switch
                        checked={item.enabled}
                        disabled={!item.can_edit || (blocked && !item.enabled)}
                        aria-label={`${name} on`}
                        onCheckedChange={(enabled) => void change(updateIntegration(item.id, { enabled }), 'Couldn’t change the addon')}
                    />
                }
            >
                {off && <TurnedOffNote page="addons" />}
                {wrong && <p className="type-ui break-words text-failed-text">{wrong}</p>}
                {kind && item.can_edit && !blocked ? (
                    <AddonForm
                        key={saves[item.id] ?? 0}
                        kind={kind}
                        mode="manage"
                        item={item}
                        onRemove={() => setRemoving(item)}
                        onForgetSignins={() => setForgetting(true)}
                        onSave={async (_kind, settings) => {
                            await updateIntegration(item.id, { settings })
                            await reload()
                            setSaves((s) => ({ ...s, [item.id]: (s[item.id] ?? 0) + 1 }))
                            toast.success(`${name} saved`)
                        }}
                    />
                ) : (
                    <>
                        <p className="max-w-[60ch] type-ui-para text-muted">{kind?.description ?? 'An addon on this agent.'}</p>
                        {item.can_edit && (
                            <div className="flex">
                                <RemoveLink onClick={() => setRemoving(item)}>Remove {name}</RemoveLink>
                            </div>
                        )}
                    </>
                )}
            </EntryRow>
        )
    }

    const items = data?.items ?? []
    const addButton = data?.can_manage && (
        <Button variant="primary" icon="plus" onClick={() => setChoosing(true)}>
            Add addon
        </Button>
    )
    const loaded = !!data && !!kinds
    return (
        <AgentSecretsProvider agentId={agentId}>
            <ConnectionsFrame
                tab="addons"
                actions={
                    loaded && (
                        <>
                            {items.length > 0 && addButton}
                            <MoreMenu label="More for Addons">
                                <MenuItem label="Recent changes" onClick={() => setChanges(true)} />
                            </MoreMenu>
                        </>
                    )
                }
            >
                {error && !data ? (
                    <PageEmpty kind="error" title="Couldn’t load addons" message={error.message} />
                ) : !loaded ? (
                    <Skeleton lines={4} />
                ) : (
                    <>
                        {items.length === 0 ? (
                            <PageEmpty icon="addons" title="No addons yet" message={`Addons give ${agentName} more to work with: the web, documents, commands.`} action={addButton} />
                        ) : (
                            <EntryList aria-label="Addons" className="mt-0">
                                {items.map(row)}
                            </EntryList>
                        )}
                        <div className="mt-24 flex flex-col gap-12">
                            <SelfManagementFold agentId={agentId} />
                            <TextLink arrow="forward" className="self-start" onClick={go(`/${agentId}/mcp`).onSelect}>
                                Need something else? Connect an MCP server
                            </TextLink>
                        </div>
                    </>
                )}

                <IntegrationChanges agentId={agentId} open={changes} onClose={() => setChanges(false)} />

                <AddonCatalogue
                    open={choosing}
                    onClose={() => setChoosing(false)}
                    addons={available.map((k) => ({ kind: k.id, name: k.name, description: k.description, state: k.fields.length > 0 || k.warning ? 'setup' : 'add' }))}
                    onPick={(id) => {
                        const k = kindOf(id)
                        if (!k) return
                        setChoosing(false)
                        if (k.warning) setWarning(k)
                        else add(k)
                    }}
                />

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
                    onClose={() => setInstalling(null)}
                    onSave={async (kind, settings) => {
                        await createIntegration(agentId, { kind: kind.id, name: kind.name, settings })
                        setInstalling(null)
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
            </ConnectionsFrame>
        </AgentSecretsProvider>
    )
}
