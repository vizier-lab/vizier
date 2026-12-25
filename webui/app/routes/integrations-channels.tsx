import { Button, EntryList, EntryRow, IntegrationLogo, KeyValueList, MenuItem, MoreMenu, Skeleton, Switch } from '@vizier/design'
import { useEffect, useState, type ReactNode } from 'react'
import { useParams } from 'react-router'
import { createIntegration, integrationKinds, removeIntegration, updateIntegration, type IntegrationItem } from '../api/endpoints/integrations'
import { joinNames } from '../lib/connect'
import { cardState } from '../lib/integrations'
import { useIntegrationList } from '../lib/useIntegrationList'
import { draftOf, isComplete, settingsOf, type WhatsAppDraft } from '../lib/whatsapp'
import { IntegrationChanges } from '../screens/integrations/IntegrationChanges'
import { InlineForm, RemoveLink } from '../screens/integrations/InlineForm'
import { TurnedOffNote, useTurnedOffLabel } from '../screens/integrations/TurnedOff'
import { WhatsAppDetails, WhatsAppFields } from '../screens/integrations/WhatsApp'
import { ConfirmDialog } from '../screens/shared/ConfirmDialog'
import { PageEmpty } from '../screens/shared/Entries'
import { ConnectionsFrame } from '../screens/integrations/ConnectionsFrame'
import { useAgents } from '../stores/agents'
import { findRefs, holdsRef } from '../lib/secretRefs'
import { SecretInput } from '../screens/secrets/SecretInput'
import { AgentSecretsProvider, useSecretSource } from '../screens/secrets/SecretsProvider'
import { hasCapability, useCapabilities } from '../stores/capabilities'
import { toast } from '../stores/toasts'

const PLATFORMS = [
    { value: 'discord', label: 'Discord' },
    { value: 'telegram', label: 'Telegram' },
    { value: 'whatsapp', label: 'WhatsApp' },
] as const

/** The platforms this build can connect to: each is its own `channel/<platform>` capability. */
export const builtPlatforms = (features: string[] | null) => PLATFORMS.filter((p) => hasCapability(features, `channel/${p.value}`))

/** What the page says when this build has no chat platform at all. */
export const NO_PLATFORMS_MESSAGE = `This server was built without ${joinNames(PLATFORMS.map((p) => p.label))}. The agent still talks in the WebUI.`

const platformLabel = (kind: string) => PLATFORMS.find((p) => p.value === kind)?.label ?? kind

type Row = { key: string; kind: string; item?: IntegrationItem }

/** A row for every platform, connected or not. One this build lacks shows only if it is connected. */
export function channelRows(platforms: readonly { value: string }[], items: IntegrationItem[]): Row[] {
    const order: string[] = PLATFORMS.map((p) => p.value)
    const rows: Row[] = items.map((item) => ({ key: item.id, kind: item.kind, item }))
    for (const { value } of platforms) if (!items.some((i) => i.kind === value)) rows.push({ key: value, kind: value })
    return rows.sort((a, b) => order.indexOf(a.kind) - order.indexOf(b.kind))
}

const failureOf = (item: IntegrationItem): string | undefined => {
    const s = item.status
    if (s.state === 'failed' || s.state === 'reconnecting' || s.state === 'unreachable') return s.last_error
    if (s.state === 'incomplete') return item.kind === 'whatsapp' ? 'Its phone number or allowed numbers are not set.' : 'No bot token is set.'
    return undefined
}

/** Where a connection stands, in a word or two. */
function standing(item?: IntegrationItem): { fact: string; tone?: 'failed' | 'waiting' } {
    if (!item) return { fact: 'Not connected' }
    switch (cardState(item.status, item.enabled)) {
        case 'turned-off':
            return { fact: 'Turned off by an admin' }
        case 'disabled':
            return { fact: 'Off' }
        case 'failed':
            return { fact: 'Not working', tone: 'failed' }
        case 'reading':
            return { fact: 'Connected' }
        case 'pairing':
            return { fact: 'Waiting to be paired', tone: 'waiting' }
        case 'installed':
            return { fact: 'Connecting', tone: 'waiting' }
    }
}

/** Where the agent talks besides the WebUI: one row per platform, which opens to connect or change it. */
export default function IntegrationsChannels() {
    const { agentId = '' } = useParams()
    const { data, error, reload } = useIntegrationList(agentId, 'channel')
    const agentName = useAgents((s) => s.agents.find((a) => a.agent_id === agentId)?.name) ?? agentId
    const [off, setOff] = useState<string[]>([])
    useEffect(() => {
        // Not knowing only offers a platform the server would refuse, with its reason.
        integrationKinds('channel').then((kinds) => setOff(kinds.filter((k) => k.turned_off).map((k) => k.id)), () => {})
    }, [])
    const turnedOff = useTurnedOffLabel('channels')
    const built = builtPlatforms(useCapabilities((s) => s.features))
    const platforms = built.filter((p) => !off.includes(p.value))
    // By platform, not by connection, so a row stays open while what is under it is connected.
    const [open, setOpen] = useState<Record<string, boolean>>({})
    const [changes, setChanges] = useState(false)
    const [deleting, setDeleting] = useState<IntegrationItem | null>(null)

    const change = async (what: Promise<unknown>, failure: string) => {
        try {
            await what
            await reload()
        } catch (e) {
            toast.error(failure, e instanceof Error ? e.message : undefined)
        }
    }
    const connect = async (kind: string, settings: Record<string, unknown>) => {
        await createIntegration(agentId, { kind, name: platformLabel(kind), settings })
        await reload()
    }
    const save = async (item: IntegrationItem, settings: Record<string, unknown>) => {
        await updateIntegration(item.id, { settings })
        await reload()
    }

    const row = ({ key, kind, item }: Row) => {
        const { fact, tone } = standing(item)
        const isOff = item?.status.state === 'turned_off'
        // Nothing to open for someone who may not connect it.
        const body = item ? (
            <Connection item={item} onSave={(settings) => save(item, settings)} onDelete={() => setDeleting(item)} />
        ) : data?.can_manage ? (
            <Connect kind={kind} onConnect={(settings) => connect(kind, settings)} />
        ) : undefined
        return (
            <EntryRow
                key={key}
                lead={<IntegrationLogo kind={kind} size={24} />}
                name={platformLabel(kind)}
                fact={fact}
                tone={tone}
                off={isOff || (!!item && !item.enabled)}
                open={!!open[kind]}
                onOpenChange={(o) => setOpen((s) => ({ ...s, [kind]: o }))}
                action={
                    item && !isOff && (
                        <Switch
                            checked={item.enabled}
                            disabled={!item.can_edit}
                            aria-label={`${platformLabel(kind)} on`}
                            onCheckedChange={(enabled) => void change(updateIntegration(item.id, { enabled }), 'Couldn’t change the connection')}
                        />
                    )
                }
            >
                {body}
            </EntryRow>
        )
    }

    const rows = data ? channelRows(platforms, data.items) : []
    return (
        <AgentSecretsProvider agentId={agentId}>
            <ConnectionsFrame
                tab="channels"
                actions={
                    rows.length > 0 && (
                        <MoreMenu label="More for Channels">
                            <MenuItem label="Recent changes" onClick={() => setChanges(true)} />
                        </MoreMenu>
                    )
                }
            >
                {error && !data ? (
                    <PageEmpty kind="error" title="Couldn’t load channels" message={error.message} />
                ) : !data ? (
                    <Skeleton lines={3} />
                ) : rows.length === 0 && built.length > 0 ? (
                    <PageEmpty
                        kind="empty"
                        icon="channels"
                        title="Chat platforms are turned off"
                        message={turnedOff ? <>{turnedOff}. The agent still talks in the WebUI.</> : 'An admin turned them off for every agent. The agent still talks in the WebUI.'}
                    />
                ) : rows.length === 0 ? (
                    <PageEmpty kind="empty" icon="channels" title="No chat platforms in this build" message={NO_PLATFORMS_MESSAGE} />
                ) : (
                    <>
                        <EntryList aria-label="Channels" className="mt-0">
                            {rows.map(row)}
                        </EntryList>
                        {data.items.length === 0 && <p className="pt-16 type-small text-faint">Connect one, and {agentName} answers there as well as here.</p>}
                    </>
                )}

                <IntegrationChanges agentId={agentId} open={changes} onClose={() => setChanges(false)} />
                <ConfirmDialog
                    open={deleting !== null}
                    title={`${deleting?.legacy_linked ? 'Unlink' : 'Delete'} ${deleting?.name ?? 'connection'}?`}
                    message={
                        deleting?.kind === 'whatsapp'
                            ? 'The agent stops answering on this number and its device keys are removed. Remove the linked device on the phone too.'
                            : 'The bot stops answering this agent. The bot itself is not touched.'
                    }
                    confirmLabel={deleting?.legacy_linked ? 'Unlink' : 'Delete connection'}
                    onConfirm={() => {
                        const target = deleting
                        setDeleting(null)
                        if (!target) return
                        setOpen((s) => ({ ...s, [target.kind]: false }))
                        void change(removeIntegration(agentId, target.id), 'Couldn’t remove the connection')
                    }}
                    onCancel={() => setDeleting(null)}
                />
            </ConnectionsFrame>
        </AgentSecretsProvider>
    )
}

function Connect({ kind, onConnect }: { kind: string; onConnect: (settings: Record<string, unknown>) => Promise<void> }) {
    return kind === 'whatsapp' ? (
        <WhatsAppForm submit="Connect" onSave={onConnect} />
    ) : (
        <TokenForm label="Bot token" submit="Connect" onSave={(token) => onConnect({ token })} />
    )
}

/** A connection that exists: how it is set up, or what is wrong with it. */
function Connection({ item, onSave, onDelete }: { item: IntegrationItem; onSave: (settings: Record<string, unknown>) => Promise<void>; onDelete: () => void }) {
    const [changing, setChanging] = useState(false)
    const off = item.status.state === 'turned_off'
    const failure = item.enabled ? failureOf(item) : undefined
    const broken = item.enabled && cardState(item.status, item.enabled) === 'failed'
    const remove = item.can_edit && <RemoveLink onClick={onDelete}>{item.legacy_linked ? 'Unlink connection' : 'Delete connection'}</RemoveLink>
    const done = async (settings: Record<string, unknown>) => {
        await onSave(settings)
        setChanging(false)
    }
    const whatsapp = item.kind === 'whatsapp'
    const source = useSecretSource()
    const token = String(item.settings.token ?? '')
    const missing = !!source?.names && findRefs(token).some((ref) => !source.names?.includes(ref.name))
    const editing = item.can_edit && !off && (changing || broken)
    const cancel = broken ? undefined : () => setChanging(false)
    return (
        <>
            {off && <TurnedOffNote page="channels" />}
            {failure && (
                <p className="type-ui text-failed-text">
                    {failure}
                    {missing && ' Add it to the agent’s secrets, or replace the token.'}
                </p>
            )}
            {!editing &&
                (whatsapp ? (
                    <WhatsAppDetails item={item} />
                ) : (
                    <KeyValueList
                        items={[
                            { label: 'Token', value: <span className="type-mono-sm">{token}</span> },
                            { label: 'Added by', value: item.creator_name ?? 'unknown' },
                            ...(item.legacy_linked ? [{ label: 'Also used by', value: item.legacy_linked.agents.map((a) => a.name).join(', ') || `${item.legacy_linked.others} other agents` }] : []),
                        ]}
                    />
                ))}
            {editing ? (
                whatsapp ? (
                    <WhatsAppForm submit="Save" initial={item.settings} onCancel={cancel} onSave={done} end={remove} />
                ) : (
                    <TokenForm
                        label="New bot token"
                        helper="The old token stops working for this agent as soon as this is saved."
                        submit="Replace token"
                        initial={holdsRef(token) && source?.canUse ? token : undefined}
                        onCancel={cancel}
                        onSave={(token) => done({ ...item.settings, token })}
                        end={remove}
                    />
                )
            ) : (
                item.can_edit && (
                    <div className="flex flex-wrap items-center gap-12">
                        {!off && (
                            <Button size="sm" onClick={() => setChanging(true)}>
                                {whatsapp ? 'Edit' : 'Replace token'}
                            </Button>
                        )}
                        {remove}
                    </div>
                )
            )}
        </>
    )
}

type FormProps = { submit: string; onCancel?: () => void; end?: ReactNode }

function TokenForm({ label, helper, initial = '', onSave, ...form }: FormProps & { label: string; helper?: string; initial?: string; onSave: (token: string) => Promise<void> }) {
    const [token, setToken] = useState(initial)
    return (
        <InlineForm {...form} ready={token.trim() !== ''} onSave={() => onSave(token.trim())}>
            {(problem) => <SecretInput label={label} value={token} invalid={!!problem} helper={problem ?? helper} onChange={setToken} autoFocus />}
        </InlineForm>
    )
}

function WhatsAppForm({ initial, onSave, ...form }: FormProps & { initial?: Record<string, unknown>; onSave: (settings: Record<string, unknown>) => Promise<void> }) {
    const [draft, setDraft] = useState<WhatsAppDraft>(() => draftOf(initial))
    return (
        <InlineForm {...form} ready={isComplete(draft)} onSave={() => onSave(settingsOf(draft))}>
            {(problem) => <WhatsAppFields draft={draft} onChange={setDraft} problem={problem} />}
        </InlineForm>
    )
}
