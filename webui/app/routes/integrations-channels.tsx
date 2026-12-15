import { Button, EmptyState, FilterTabs, IntegrationCard, KeyValueList, SecretField, Skeleton, TextField, Dialog } from '@vizier/design'
import { useEffect, useState } from 'react'
import { useParams } from 'react-router'
import { ApiError } from '../api/client'
import { createIntegration, integrationKinds, removeIntegration, updateIntegration, type IntegrationItem } from '../api/endpoints/integrations'
import { joinNames } from '../lib/connect'
import { cardState } from '../lib/integrations'
import { draftOf, isComplete, settingsOf, type WhatsAppDraft } from '../lib/whatsapp'
import { useIntegrationList } from '../lib/useIntegrationList'
import { ActivityCard } from '../screens/integrations/ActivityCard'
import { useTurnedOffLabel } from '../screens/integrations/TurnedOff'
import { WhatsAppDetails, WhatsAppFields } from '../screens/integrations/WhatsApp'
import { ConfirmDialog } from '../screens/shared/ConfirmDialog'
import { PageFrame } from '../screens/shared/PageFrame'
import { Panes } from '../screens/shared/Panes'
import { hasCapability, useCapabilities } from '../stores/capabilities'
import { toast } from '../stores/toasts'

const PLATFORMS = [
    { value: 'discord', label: 'Discord' },
    { value: 'telegram', label: 'Telegram' },
    { value: 'whatsapp', label: 'WhatsApp' },
] as const

type Platform = (typeof PLATFORMS)[number]['value']

/** The platforms this build can connect to: each is its own `channel/<platform>` capability. */
export const builtPlatforms = (features: string[] | null) => PLATFORMS.filter((p) => hasCapability(features, `channel/${p.value}`))

/** The empty page's invitation, naming only the platforms this build can connect to. */
export function noChannelsMessage(platforms: readonly { value: string; label: string }[]): string {
    const bots = platforms.filter((p) => p.value !== 'whatsapp').map((p) => p.label)
    const number = platforms.some((p) => p.value === 'whatsapp')
    const bot = bots.length > 0 ? `a ${joinNames(bots, 'or')} bot` : undefined
    if (bot && number) return `Connect ${bot}, or a WhatsApp number, to chat with this agent there.`
    return `Connect ${bot ?? 'a WhatsApp number'} to chat with this agent there.`
}

/** What the page says when this build has no chat platform at all. */
export const NO_PLATFORMS_MESSAGE = `This server was built without ${joinNames(PLATFORMS.map((p) => p.label))}. The agent still talks in the WebUI.`

const platformLabel = (kind: string) => PLATFORMS.find((p) => p.value === kind)?.label ?? kind

const handleOf = (item: IntegrationItem) =>
    item.kind === 'whatsapp' ? `Linked device · +${String(item.settings.phone_number ?? '')}` : `${platformLabel(item.kind)} bot`

const failureOf = (item: IntegrationItem) =>
    item.status.state === 'failed' || item.status.state === 'reconnecting' || item.status.state === 'unreachable'
        ? item.status.last_error
        : item.status.state === 'incomplete'
          ? item.kind === 'whatsapp'
              ? 'Its phone number or allowed numbers are not set.'
              : 'No bot token is set.'
          : undefined

export default function IntegrationsChannels() {
    const { agentId = '' } = useParams()
    const { data, error, reload, version } = useIntegrationList(agentId, 'channel')
    const [adding, setAdding] = useState(false)
    const [replacing, setReplacing] = useState<IntegrationItem | null>(null)
    const [editing, setEditing] = useState<IntegrationItem | null>(null)
    const [deleting, setDeleting] = useState<IntegrationItem | null>(null)
    const [off, setOff] = useState<string[]>([])
    useEffect(() => {
        // Not knowing only offers a platform the server would refuse, with its reason.
        integrationKinds('channel').then((kinds) => setOff(kinds.filter((k) => k.turned_off).map((k) => k.id)), () => {})
    }, [])
    const turnedOff = useTurnedOffLabel('channels')
    const built = builtPlatforms(useCapabilities((s) => s.features))
    const platforms = built.filter((p) => !off.includes(p.value))
    const canAdd = !!data?.can_manage && platforms.length > 0

    const change = async (what: Promise<unknown>, failure: string) => {
        try {
            await what
            await reload()
        } catch (e) {
            toast.error(failure, e instanceof Error ? e.message : undefined)
        }
    }

    return (
        <PageFrame
            fill
            title="Channels"
            meta="Where this agent talks besides the WebUI · one connection per platform"
            actions={
                canAdd ? (
                    <Button variant="primary" icon="plus" onClick={() => setAdding(true)}>
                        Add connection
                    </Button>
                ) : undefined
            }
        >
            <Panes paneLabel="Activity" pane={<ActivityCard agentId={agentId} version={version} />}>
                {error ? (
                    <EmptyState kind="error" title="Couldn’t load channels" message={error.message} />
                ) : !data ? (
                    <Skeleton className="h-120" />
                ) : data.items.length === 0 && built.length === 0 ? (
                    <EmptyState kind="empty" icon="channels" title="No chat platforms in this build" message={NO_PLATFORMS_MESSAGE} />
                ) : data.items.length === 0 && platforms.length === 0 ? (
                    <EmptyState kind="empty" icon="channels" title="Chat platforms are turned off" message={turnedOff ? <>{turnedOff}. The agent still talks in the WebUI.</> : 'An admin turned them off for every agent. The agent still talks in the WebUI.'} />
                ) : data.items.length === 0 ? (
                    <EmptyState
                        kind="empty"
                        icon="channels"
                        title="No channels yet"
                        message={noChannelsMessage(platforms)}
                        action={canAdd ? <Button variant="primary" icon="plus" onClick={() => setAdding(true)}>Add connection</Button> : undefined}
                    />
                ) : (
                    data.items.map((item) => {
                        const failure = failureOf(item)
                        const state = cardState(item.status, item.enabled)
                        return (
                            <IntegrationCard
                                key={item.id}
                                kind={item.kind}
                                name={item.name}
                                handle={handleOf(item)}
                                state={state}
                                stateLabel={state === 'turned-off' ? turnedOff : undefined}
                                enabled={item.enabled}
                                onEnabledChange={(enabled) => void change(updateIntegration(item.id, { enabled }), 'Couldn’t change the connection')}
                                failure={state === 'failed' && failure ? { title: 'This connection is not working', message: failure } : undefined}
                                actions={
                                    item.can_edit && (
                                        <>
                                            {state === 'turned-off' ? null : item.kind === 'whatsapp' ? (
                                                <Button onClick={() => setEditing(item)}>Edit</Button>
                                            ) : (
                                                <Button onClick={() => setReplacing(item)}>Replace token</Button>
                                            )}
                                            <Button variant="destructive" icon="trash" onClick={() => setDeleting(item)}>
                                                {item.legacy_linked ? 'Unlink' : 'Delete'}
                                            </Button>
                                        </>
                                    )
                                }
                            >
                                {item.kind === 'whatsapp' ? (
                                    <WhatsAppDetails item={item} />
                                ) : (
                                    <>
                                        <SecretField label="Token" masked={String(item.settings.token ?? '')} onReplace={state === 'turned-off' ? undefined : () => setReplacing(item)} />
                                        <KeyValueList
                                            items={[
                                                { label: 'Slash commands', value: 'Kept in step with the agent’s skills' },
                                                { label: 'Added by', value: item.creator_name ?? 'unknown' },
                                                ...(item.legacy_linked ? [{ label: 'Also used by', value: item.legacy_linked.agents.map((a) => a.name).join(', ') || `${item.legacy_linked.others} other agents` }] : []),
                                            ]}
                                        />
                                    </>
                                )}
                            </IntegrationCard>
                        )
                    })
                )}
            </Panes>

            <AddConnection
                platforms={platforms}
                open={adding}
                onClose={() => setAdding(false)}
                onAdd={async (kind, settings) => {
                    await createIntegration(agentId, { kind, name: platformLabel(kind), settings })
                    setAdding(false)
                    await reload()
                }}
            />

            <ReplaceToken
                item={replacing}
                onClose={() => setReplacing(null)}
                onSave={async (token) => {
                    if (!replacing) return
                    await updateIntegration(replacing.id, { settings: { ...replacing.settings, token } })
                    setReplacing(null)
                    await reload()
                }}
            />

            {editing && (
                <EditWhatsApp
                    item={editing}
                    onClose={() => setEditing(null)}
                    onSave={async (settings) => {
                        await updateIntegration(editing.id, { settings })
                        setEditing(null)
                        await reload()
                    }}
                />
            )}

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
                    if (target) void change(removeIntegration(agentId, target.id), 'Couldn’t remove the connection')
                }}
                onCancel={() => setDeleting(null)}
            />
        </PageFrame>
    )
}

type PlatformOption = (typeof PLATFORMS)[number]

function AddConnection({
    platforms,
    open,
    onClose,
    onAdd,
}: {
    platforms: PlatformOption[]
    open: boolean
    onClose: () => void
    onAdd: (kind: Platform, settings: Record<string, unknown>) => Promise<void>
}) {
    const [chosen, setKind] = useState<Platform>(platforms[0]?.value ?? 'discord')
    // The capabilities arrive after the first render; a platform the build lacks is never chosen.
    const kind = platforms.some((p) => p.value === chosen) ? chosen : (platforms[0]?.value ?? chosen)
    const [token, setToken] = useState('')
    const [whatsapp, setWhatsApp] = useState<WhatsAppDraft>(() => draftOf())
    const [busy, setBusy] = useState(false)
    const [problem, setProblem] = useState<string>()
    const ready = kind === 'whatsapp' ? isComplete(whatsapp) : token.trim() !== ''

    return (
        <Dialog open={open} title="Add connection" confirmLabel="" onConfirm={() => {}} onCancel={onClose}>
            <form
                className="flex flex-col gap-16"
                onSubmit={async (e) => {
                    e.preventDefault()
                    setBusy(true)
                    setProblem(undefined)
                    try {
                        await onAdd(kind, kind === 'whatsapp' ? settingsOf(whatsapp) : { token: token.trim() })
                        setToken('')
                        setWhatsApp(draftOf())
                    } catch (err) {
                        setProblem(err instanceof ApiError || err instanceof Error ? err.message : 'It could not be added.')
                    } finally {
                        setBusy(false)
                    }
                }}
            >
                <FilterTabs
                    aria-label="Platform"
                    options={platforms}
                    value={kind}
                    onChange={(next) => {
                        setKind(next)
                        setProblem(undefined)
                    }}
                />
                {kind === 'whatsapp' ? (
                    <WhatsAppFields draft={whatsapp} onChange={setWhatsApp} problem={problem} />
                ) : (
                    <TextField label="Bot token" mono type="password" autoComplete="off" value={token} invalid={!!problem} helper={problem} onChange={(e) => setToken(e.target.value)} autoFocus />
                )}
                <div className="flex justify-end gap-8">
                    <Button type="button" variant="ghost" onClick={onClose}>Cancel</Button>
                    <Button type="submit" variant="primary" loading={busy} disabled={!ready}>Add connection</Button>
                </div>
            </form>
        </Dialog>
    )
}

function EditWhatsApp({ item, onClose, onSave }: { item: IntegrationItem; onClose: () => void; onSave: (settings: Record<string, unknown>) => Promise<void> }) {
    const [draft, setDraft] = useState<WhatsAppDraft>(() => draftOf(item.settings))
    const [busy, setBusy] = useState(false)
    const [problem, setProblem] = useState<string>()
    return (
        <Dialog open title="Edit WhatsApp connection" confirmLabel="" onConfirm={() => {}} onCancel={onClose}>
            <form
                className="flex flex-col gap-16"
                onSubmit={async (e) => {
                    e.preventDefault()
                    setBusy(true)
                    setProblem(undefined)
                    try {
                        await onSave(settingsOf(draft))
                    } catch (err) {
                        setProblem(err instanceof Error ? err.message : 'It could not be saved.')
                    } finally {
                        setBusy(false)
                    }
                }}
            >
                <WhatsAppFields draft={draft} onChange={setDraft} problem={problem} />
                <div className="flex justify-end gap-8">
                    <Button type="button" variant="ghost" onClick={onClose}>Cancel</Button>
                    <Button type="submit" variant="primary" loading={busy} disabled={!isComplete(draft)}>Save</Button>
                </div>
            </form>
        </Dialog>
    )
}

function ReplaceToken({ item, onClose, onSave }: { item: IntegrationItem | null; onClose: () => void; onSave: (token: string) => Promise<void> }) {
    const [token, setToken] = useState('')
    const [busy, setBusy] = useState(false)
    const [problem, setProblem] = useState<string>()
    return (
        <Dialog open={item !== null} title="Replace token" confirmLabel="" onConfirm={() => {}} onCancel={onClose}>
            <form
                className="flex flex-col gap-16"
                onSubmit={async (e) => {
                    e.preventDefault()
                    setBusy(true)
                    setProblem(undefined)
                    try {
                        await onSave(token.trim())
                        setToken('')
                    } catch (err) {
                        setProblem(err instanceof Error ? err.message : 'It could not be saved.')
                    } finally {
                        setBusy(false)
                    }
                }}
            >
                <TextField label="New bot token" mono type="password" autoComplete="off" value={token} invalid={!!problem} helper={problem ?? 'The old token stops working for this agent as soon as this is saved.'} onChange={(e) => setToken(e.target.value)} autoFocus />
                <div className="flex justify-end gap-8">
                    <Button type="button" variant="ghost" onClick={onClose}>Cancel</Button>
                    <Button type="submit" variant="primary" loading={busy} disabled={!token.trim()}>Replace token</Button>
                </div>
            </form>
        </Dialog>
    )
}
