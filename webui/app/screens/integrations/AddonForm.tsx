import { Button, Dialog, Notice, Select, SwitchRow, Textarea, TextField, ToolList } from '@vizier/design'
import { useEffect, useRef, useState } from 'react'
import { ApiError } from '../../api/client'
import {
    listIntegrations,
    startOAuth,
    type IntegrationItem,
    type Kind,
    type KindField,
} from '../../api/endpoints/integrations'
import { transport } from '../../api/transport'
import { WEB_BROWSER_ADDON } from '../../lib/clientTools/browser'
import { ADDON_TOOLS, attentionMessage, attentionReason, hasGrant } from '../../lib/integrations'
import { openAuthorizeWindow, pollOAuthIntegration } from '../../lib/oauth'

export type SaveAddon = (kind: Kind, settings: Record<string, unknown>) => Promise<void>

/** Install a new addon, or edit the settings of one already on the agent. */
export function AddonDialog({
    kind,
    mode,
    item,
    initial,
    agentId,
    onClose,
    onSave,
    onRefresh,
    onRemove,
    onForgetSignins,
}: {
    kind: Kind | null
    mode: 'install' | 'manage'
    item?: IntegrationItem
    /** Install: settings entered before, for an addon chosen for an agent that isn't created yet. */
    initial?: Record<string, unknown>
    /** The agent the integration belongs to; needed to start an OAuth flow. */
    agentId?: string
    onClose: () => void
    onSave: SaveAddon
    /** Asked to reload the integration after a connect flow settles. */
    onRefresh?: () => void | Promise<void>
    onRemove?: () => void
    /** For the Web browser addon, in the desktop app. */
    onForgetSignins?: () => void
}) {
    return (
        <Dialog
            open={kind !== null}
            title={mode === 'install' ? `Add ${kind?.name ?? 'addon'}` : `${kind?.name ?? 'Addon'} settings`}
            size="lg"
            confirmLabel=""
            onConfirm={() => {}}
            onCancel={onClose}
        >
            {kind && (
                <AddonForm
                    key={`${mode}-${item?.id ?? kind.id}`}
                    kind={kind}
                    mode={mode}
                    item={item}
                    initial={initial}
                    agentId={agentId}
                    onClose={onClose}
                    onSave={onSave}
                    onRefresh={onRefresh}
                    onRemove={onRemove}
                    onForgetSignins={onForgetSignins}
                />
            )}
        </Dialog>
    )
}

export function AddonForm({
    kind,
    mode,
    item,
    initial,
    agentId,
    onClose,
    onSave,
    onRefresh,
    onRemove,
    onForgetSignins,
}: {
    kind: Kind
    mode: 'install' | 'manage'
    item?: IntegrationItem
    initial?: Record<string, unknown>
    agentId?: string
    onClose: () => void
    onSave: SaveAddon
    onRefresh?: () => void | Promise<void>
    onRemove?: () => void
    onForgetSignins?: () => void
}) {
    const editable = kind.fields.filter((f) => !f.generated)
    const [values, setValues] = useState<Record<string, unknown>>(() => {
        const defaults = Object.fromEntries(editable.filter((f) => f.default !== undefined).map((f) => [f.key, f.default]))
        if (mode === 'manage' && item) {
            // Secrets stay out of the fields: the masked value is the placeholder, and an empty
            // field means "keep it". Generated non-secrets stay in `values` so a save keeps them.
            const next: Record<string, unknown> = { ...defaults, ...item.settings }
            for (const field of kind.fields) if (field.type === 'secret') next[field.key] = ''
            return next
        }
        return { ...defaults, ...initial }
    })
    const [showAdvanced, setShowAdvanced] = useState(() => editable.some((f) => f.advanced && Boolean(values[f.key])))
    const [busy, setBusy] = useState(false)
    const [connecting, setConnecting] = useState(false)
    const [dirty, setDirty] = useState(false)
    const [problem, setProblem] = useState<string>()
    const [account, setAccount] = useState<string | undefined>(() => {
        const value = item?.settings.account
        return typeof value === 'string' && value.trim() ? value : undefined
    })
    const [attention, setAttention] = useState<string | undefined>(() => (item ? attentionReason(item) : undefined))
    const alive = useRef(true)

    useEffect(() => {
        alive.current = true
        return () => {
            alive.current = false
        }
    }, [])

    const present = (field: KindField) => {
        if (String(values[field.key] ?? '').trim() !== '') return true
        // A stored secret shows only as a mask; an empty field means "keep the saved one".
        return mode === 'manage' && field.type === 'secret' && String(item?.settings[field.key] ?? '').trim() !== ''
    }
    const ready = editable.every((f) => !f.required || present(f))
    const tools = ADDON_TOOLS[kind.id]
    const signins = kind.id === WEB_BROWSER_ADDON && mode === 'manage' && transport.desktop ? onForgetSignins : undefined
    const canConnect = Boolean(kind.oauth && item && agentId)
    const connected = Boolean(account) || (item ? hasGrant(item.settings) : false)

    // A secret left blank means "keep the stored one": it is left out of the request.
    const settings = Object.fromEntries(
        kind.fields.flatMap((f) => {
            const value = values[f.key]
            if (f.type === 'secret' && !String(value ?? '').trim()) return []
            if (value === undefined) return []
            return [[f.key, value]]
        })
    )

    const changeField = (key: string, value: unknown) => {
        setDirty(true)
        setValues((s) => ({ ...s, [key]: value }))
    }

    const connect = async () => {
        if (!item || !agentId || connecting) return
        setConnecting(true)
        setProblem(undefined)
        try {
            await openAuthorizeWindow(() => startOAuth(agentId, item.id))
            const settled = await pollOAuthIntegration(
                async () => {
                    const page = await listIntegrations(agentId, 'addon')
                    return page.items.find((entry) => entry.id === item.id)
                },
                { stopped: () => !alive.current }
            )
            if (!alive.current) return
            if (!settled) {
                setProblem('Still waiting for sign-in. Finish in the browser window, then press Connect again.')
                return
            }
            const nextAccount = settled.settings.account
            setAccount(typeof nextAccount === 'string' && nextAccount.trim() ? nextAccount : undefined)
            setAttention(attentionReason(settled))
            setValues((prev) => {
                const next = { ...prev }
                for (const field of kind.fields) {
                    if (field.generated) next[field.key] = field.type === 'secret' ? '' : settled.settings[field.key]
                }
                return next
            })
            await onRefresh?.()
        } catch (err) {
            setProblem(err instanceof ApiError || err instanceof Error ? err.message : 'It could not start the sign-in.')
        } finally {
            if (alive.current) setConnecting(false)
        }
    }

    return (
        <form
            className="flex flex-col gap-16"
            onSubmit={async (e) => {
                e.preventDefault()
                setBusy(true)
                setProblem(undefined)
                try {
                    await onSave(kind, settings)
                    setDirty(false)
                } catch (err) {
                    setProblem(err instanceof ApiError || err instanceof Error ? err.message : mode === 'install' ? 'It could not be added.' : 'It could not be saved.')
                } finally {
                    setBusy(false)
                }
            }}
        >
            <p className="-mt-4 type-ui-para text-muted">{kind.description}</p>
            {attention && (
                <Notice tone="retrying" icon="alert" title="Needs attention">
                    {attentionMessage(attention)}
                </Notice>
            )}
            {kind.oauth && account && (
                <div className="flex items-center justify-between gap-12 rounded-lg border border-border bg-ground px-16 py-12">
                    <span className="type-small text-muted">Connected account</span>
                    <span className="truncate type-mono-sm text-fg">{account}</span>
                </div>
            )}
            {kind.fields.length === 0 ? (
                !signins && <p className="rounded-lg border border-border bg-ground px-16 py-12 type-small text-muted">This addon needs nothing else. Its tools are ready the moment it is added.</p>
            ) : (
                <div className="flex flex-col gap-16">
                    {editable
                        .filter((f) => !f.advanced)
                        .map((f) => (
                            <AddonField
                                key={f.key}
                                field={f}
                                value={values[f.key]}
                                stored={mode === 'manage' ? item?.settings[f.key] : undefined}
                                onChange={(value) => changeField(f.key, value)}
                            />
                        ))}
                    {editable.some((f) => f.advanced) && (
                        <>
                            <Button
                                type="button"
                                variant="ghost"
                                size="sm"
                                icon={showAdvanced ? 'chevron-down' : 'chevron-right'}
                                className="self-start"
                                aria-expanded={showAdvanced}
                                onClick={() => setShowAdvanced(!showAdvanced)}
                            >
                                Optional checks
                            </Button>
                            {showAdvanced &&
                                editable
                                    .filter((f) => f.advanced)
                                    .map((f) => (
                                        <AddonField
                                            key={f.key}
                                            field={f}
                                            value={values[f.key]}
                                            stored={mode === 'manage' ? item?.settings[f.key] : undefined}
                                            onChange={(value) => changeField(f.key, value)}
                                        />
                                    ))}
                        </>
                    )}
                </div>
            )}
            {kind.oauth && !item && (
                <p className="type-small text-muted">Save the addon first, then press Connect on its card to sign in.</p>
            )}
            {kind.oauth && item && !account && !attention && (
                <p className="type-small text-muted">No account connected yet. Press Connect to sign in with your provider.</p>
            )}
            {kind.oauth && item && dirty && <p className="type-small text-faint">Save your changes before connecting.</p>}
            {connecting && <p className="type-small text-muted">Waiting for sign-in to finish in the browser window…</p>}
            {signins && (
                <div className="flex flex-col items-start gap-8">
                    <span className="type-ui-medium text-soft">Sign-ins</span>
                    <span className="type-small text-muted">A site you sign in to stays signed in for this agent, in all its conversations.</span>
                    <Button type="button" size="sm" onClick={signins}>
                        Forget sign-ins
                    </Button>
                </div>
            )}
            {tools && (
                <div className="flex flex-col gap-8">
                    <span className="type-ui-medium text-soft">Its tools</span>
                    <ToolList tools={tools} />
                </div>
            )}
            {problem && <p className="type-small text-failed-text">{problem}</p>}
            <div className="flex flex-wrap items-center justify-end gap-8 pt-4">
                {mode === 'manage' && onRemove && (
                    <Button type="button" variant="destructive" icon="trash" className="mr-auto" onClick={onRemove}>
                        Remove
                    </Button>
                )}
                {kind.fields.length > 0 && (
                    <Button type="button" variant="ghost" onClick={onClose}>
                        Cancel
                    </Button>
                )}
                {canConnect && (
                    <Button
                        type="button"
                        variant={attention || !connected ? 'primary' : 'secondary'}
                        icon="link"
                        loading={connecting}
                        disabled={busy || dirty || connecting}
                        onClick={() => void connect()}
                    >
                        Connect
                    </Button>
                )}
                {mode === 'manage' && kind.fields.length === 0 ? (
                    <Button type="button" variant="primary" onClick={onClose}>
                        Done
                    </Button>
                ) : (
                    <Button type="submit" variant="primary" loading={busy} disabled={!ready}>
                        {mode === 'install' ? 'Add addon' : 'Save'}
                    </Button>
                )}
            </div>
        </form>
    )
}

function AddonField({ field, value, stored, onChange }: { field: KindField; value: unknown; stored: unknown; onChange: (value: unknown) => void }) {
    if (field.type === 'bool') {
        return <SwitchRow label={field.label} checked={Boolean(value ?? field.default)} onCheckedChange={onChange} />
    }
    if (field.type === 'select' && field.options?.length) {
        return (
            <Select
                label={field.label}
                value={String(value ?? field.default ?? '')}
                options={(field.options ?? []).map((option) => ({ value: option, label: option }))}
                onChange={onChange}
            />
        )
    }
    if (field.key === 'env' || field.type === 'secret_map' || field.type === 'string_list') {
        return (
            <Textarea
                label={field.label}
                mono
                rows={4}
                value={String(value ?? '')}
                placeholder={stored ? String(stored) : undefined}
                helper={
                    stored
                        ? 'One KEY=value per line. Blank lines and # comments are skipped. Leave empty to keep the saved values.'
                        : 'One KEY=value per line. Blank lines and # comments are skipped.'
                }
                onChange={(e) => onChange(e.target.value)}
            />
        )
    }
    if (field.type === 'secret') {
        return (
            <TextField
                label={field.label}
                mono
                type="password"
                autoComplete="off"
                value={String(value ?? '')}
                placeholder={stored ? String(stored) : undefined}
                helper={stored ? 'Leave empty to keep the saved value.' : undefined}
                onChange={(e) => onChange(e.target.value)}
            />
        )
    }
    return (
        <TextField
            label={field.label}
            mono={field.required}
            value={String(value ?? '')}
            onChange={(e) => onChange(e.target.value)}
        />
    )
}
