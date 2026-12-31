import { ModelSelect } from '../agents/ModelSelect'
import { Button, Dialog, IconButton, ManagedField, Select, SettingsFold, SwitchRow, Textarea, TextField, ToolList } from '@vizier/design'
import { useState } from 'react'
import { ApiError } from '../../api/client'
import type { IntegrationItem, Kind, KindField, PolicyNote } from '../../api/endpoints/integrations'
import { ADDON_TOOLS } from '../../lib/integrations'
import { holdsRef } from '../../lib/secretRefs'
import { SecretInput, SecretTextarea } from '../secrets/SecretInput'
import { lockReason, useSecretSource } from '../secrets/SecretsProvider'
import { DeleteButton } from '../shared/Entries'

export type SaveAddon = (kind: Kind, settings: Record<string, unknown>) => Promise<void>

/** Install a new addon: what it is, its settings and its tools, read before it is added. */
export function AddonDialog({
    kind,
    initial,
    onClose,
    onSave,
}: {
    kind: Kind | null
    /** Settings entered before, for an addon chosen for an agent that isn't created yet. */
    initial?: Record<string, unknown>
    onClose: () => void
    onSave: SaveAddon
}) {
    return (
        <Dialog open={kind !== null} title={`Add ${kind?.name ?? 'addon'}`} size="lg" confirmLabel="" onConfirm={() => {}} onCancel={onClose}>
            {kind && <AddonForm key={kind.id} kind={kind} mode="install" initial={initial} onClose={onClose} onSave={onSave} />}
        </Dialog>
    )
}

/** An addon's settings: in the dialog that adds it, or under its row once it is on the agent. */
export function AddonForm({
    kind,
    mode,
    item,
    initial,
    onClose,
    onSave,
    onRemove,
}: {
    kind: Kind
    mode: 'install' | 'manage'
    item?: IntegrationItem
    initial?: Record<string, unknown>
    /** Left out under a row, which has its own way to close. */
    onClose?: () => void
    onSave: SaveAddon
    onRemove?: () => void
}) {
    const [values, setValues] = useState<Record<string, unknown>>(() => {
        if (mode === 'manage' && item) {
            // Secrets stay out of the fields: the masked value is the placeholder, and an empty
            // field means "keep it". A reference to a stored one is no secret, and fills its field.
            const next: Record<string, unknown> = { ...item.settings }
            for (const key of item.policy?.defaults ?? []) next[key] ??= item.policy?.values[key]
            for (const field of kind.fields) if (field.type === 'secret' && !holdsRef(next[field.key])) next[field.key] = ''
            return next
        }
        return { ...kindDefaults(kind), ...initial }
    })
    const [busy, setBusy] = useState(false)
    const [problem, setProblem] = useState<string>()
    const managed = item?.policy?.locked ?? []
    const ready = kind.fields.every((f) => managed.includes(f.key) || !f.required || String(values[f.key] ?? '').trim() !== '')
    const tools = ADDON_TOOLS[kind.id]

    const secrets = kind.fields.filter((f) => f.type === 'secret')
    const locked = lockReason(useSecretSource(), kind.name, secrets.map((f) => values[f.key]))

    // A secret left blank means "keep the stored one": it is left out of the request, unless what
    // was there is a reference, which was in the field to be cleared.
    const settings = Object.fromEntries(
        kind.fields.flatMap((f) => {
            // Someone else's: what this agent had for it is kept, and not sent back.
            if (managed.includes(f.key)) return []
            const value = values[f.key]
            if (f.type === 'secret' && !String(value ?? '').trim() && !holdsRef(item?.settings[f.key])) return []
            return [[f.key, value]]
        })
    )

    return (
        <form
            className="flex flex-col gap-16"
            onSubmit={async (e) => {
                e.preventDefault()
                setBusy(true)
                setProblem(undefined)
                try {
                    await onSave(kind, settings)
                } catch (err) {
                    setProblem(err instanceof ApiError || err instanceof Error ? err.message : mode === 'install' ? 'It could not be added.' : 'It could not be saved.')
                } finally {
                    setBusy(false)
                }
            }}
        >
            <p className="max-w-[60ch] type-ui-para text-muted">{kind.description}</p>
            {kind.fields.length === 0 ? (
                <p className="type-small text-faint">{mode === 'install' ? 'It needs nothing else. Its tools are ready the moment it is added.' : 'Nothing to set up.'}</p>
            ) : (
                <KindFields kind={kind} values={values} policy={item?.policy} locked={locked} stored={mode === 'manage' ? item?.settings : undefined} onChange={(key, value) => setValues((s) => ({ ...s, [key]: value }))} />
            )}
            {tools && (
                <SettingsFold label="Its tools" summary={tools.length === 1 ? '1 tool' : `${tools.length} tools`}>
                    <ToolList tools={tools} />
                </SettingsFold>
            )}
            {problem && <p role="alert" className="type-small text-failed-text">{problem}</p>}
            <div className="flex flex-wrap items-center gap-12">
                {(mode === 'install' || kind.fields.length > 0) && (
                    <Button type="submit" size={mode === 'manage' ? 'sm' : undefined} variant="primary" loading={busy} disabled={!ready} className={onClose && 'order-last ml-auto'}>
                        {mode === 'install' ? 'Add addon' : 'Save'}
                    </Button>
                )}
                {onClose && (
                    <Button type="button" variant="ghost" onClick={onClose}>
                        Cancel
                    </Button>
                )}
                {onRemove && <DeleteButton className="ml-auto" onClick={onRemove}>Remove {kind.name}</DeleteButton>}
            </div>
        </form>
    )
}

/** What a kind starts from before anything is typed. */
export const kindDefaults = (kind: Kind): Record<string, unknown> => Object.fromEntries(kind.fields.filter((f) => f.default !== undefined).map((f) => [f.key, f.default]))

/** Every setting of a kind, by its type. `only` narrows it to some of them. */
export function KindFields({
    kind,
    values,
    stored,
    only,
    locked,
    policy,
    onChange,
}: {
    kind: Kind
    values: Record<string, unknown>
    /** What is saved already, with its secrets masked. */
    stored?: Record<string, unknown>
    only?: string[]
    /** Why nothing can be changed but taking out the secret it uses. */
    locked?: string
    /** What an administrator decided: those fields aren't this person's. */
    policy?: PolicyNote | null
    onChange: (key: string, value: unknown) => void
}) {
    return (
        <div className="flex flex-col gap-16">
            {locked && <p className="type-small text-muted">{locked}</p>}
            {kind.fields
                .filter((f) => !only || only.includes(f.key))
                .map((f) => policy?.locked.includes(f.key) ? (
                    <ManagedField key={f.key} label={f.label} value={managedValue(policy.values[f.key])} />
                ) : (
                    <AddonField key={f.key} locked={!!locked} field={f} value={values[f.key]} stored={stored?.[f.key]} onChange={(value) => onChange(f.key, value)} />
                ))}
        </div>
    )
}

const managedValue = (value: unknown) => (typeof value === 'boolean' ? (value ? 'On' : 'Off') : value === undefined || value === null || value === '' ? undefined : Array.isArray(value) ? value.join(', ') : String(value))

/** A list, one entry a line. What is being typed is kept as it is, blank lines too. */
function ListField({ label, value, locked, onChange }: { label: string; value: string[]; locked: boolean; onChange: (value: string[]) => void }) {
    const [text, setText] = useState(() => value.join('\n'))
    const lines = (t: string) => t.split('\n').map((l) => l.trim()).filter(Boolean)
    const shown = lines(text).join('\n') === value.join('\n') ? text : value.join('\n')
    return (
        <Textarea
            label={label}
            rows={3}
            readOnly={locked}
            helper="One a line."
            value={shown}
            onChange={(e) => {
                setText(e.target.value)
                onChange(lines(e.target.value))
            }}
        />
    )
}

/** One setting of a kind, by its type. */
export function AddonField({ field, value, stored, locked, onChange }: { field: KindField; locked: boolean; value: unknown; stored: unknown; onChange: (value: unknown) => void }) {
    if (field.type === 'bool') {
        return <SwitchRow disabled={locked} label={field.label} checked={Boolean(value ?? field.default)} onCheckedChange={onChange} />
    }
    if (field.type === 'select' && field.options?.length) {
        return (
            <Select
                label={field.label}
                disabled={locked}
                value={String(value ?? field.default ?? '')}
                options={(field.options ?? []).map((option) => ({ value: option, label: option }))}
                onChange={onChange}
            />
        )
    }
    if (field.type === 'model') {
        const chosen = (value ?? field.default ?? {}) as { provider?: string; model?: string }
        const empty = !chosen.provider && !chosen.model
        return (
            <div role="group" aria-label={field.label} className="flex flex-col gap-10">
                <span className="type-ui-medium text-fg">{field.label}</span>
                <ModelSelect compact disabled={locked} provider={chosen.provider ?? ''} model={chosen.model ?? ''} onChange={({ provider, model }) => onChange({ provider, model })} />
                {empty ? (
                    <p className="type-small text-faint">Left empty, it uses the agent’s chat model.</p>
                ) : (
                    <Button size="sm" variant="ghost" className="self-start" disabled={locked} onClick={() => onChange(null)}>
                        Use the agent’s chat model
                    </Button>
                )}
            </div>
        )
    }
    if (field.type === 'number') {
        return <TextField label={field.label} type="number" step={1} readOnly={locked} value={value == null ? '' : String(value)} onChange={(e) => onChange(e.target.value === '' ? null : Math.trunc(Number(e.target.value)))} />
    }
    if (field.type === 'code') {
        return <Textarea label={field.label} mono rows={8} readOnly={locked} value={String(value ?? '')} onChange={(e) => onChange(e.target.value)} />
    }
    if (field.type === 'string_list' && field.key !== 'env') return <ListField label={field.label} locked={locked} value={Array.isArray(value) ? value.map(String) : []} onChange={onChange} />
    const text = String(value ?? '')
    const takeOut = locked && holdsRef(value) && <IconButton variant="ghost" size="sm" icon="close" aria-label={`Take the secret out of ${field.label}`} title="Take the secret out" onClick={() => onChange('')} />
    if (field.key === 'env' || field.type === 'secret_map' || field.type === 'string_list') {
        const lines = 'One KEY=value per line. Blank lines and # comments are skipped.'
        const props = {
            label: field.label,
            rows: 4,
            value: text,
            // A stored reference is in the field already, so clearing it clears it.
            placeholder: stored && !holdsRef(stored) ? String(stored) : undefined,
            helper: stored && !holdsRef(stored) ? `${lines} Leave empty to keep the saved values.` : lines,
            readOnly: locked,
        }
        if (takeOut) return <Textarea {...props} mono action={takeOut} />
        if (field.type === 'secret') return <SecretTextarea {...props} onChange={onChange} />
        return <Textarea {...props} mono onChange={(e) => onChange(e.target.value)} />
    }
    if (field.type === 'secret') {
        const kept = !!stored && !holdsRef(stored)
        const props = { label: field.label, value: text, placeholder: kept ? String(stored) : undefined, helper: kept ? 'Leave empty to keep the saved value.' : undefined }
        if (takeOut) return <TextField {...props} mono readOnly action={takeOut} />
        return <SecretInput {...props} readOnly={locked} onChange={onChange} />
    }
    return (
        <TextField
            label={field.label}
            mono={field.required}
            readOnly={locked}
            value={text}
            onChange={(e) => onChange(e.target.value)}
        />
    )
}
