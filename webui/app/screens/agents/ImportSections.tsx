import { Button, Dialog, EntryList, EntryRow, Icon, RequirementRow, SettingsSection, Switch, TextField, type RequirementState } from '@vizier/design'
import { useState } from 'react'
import type { ImportPlan, IntegrationChoice } from '../../api/endpoints/agentFile'
import type { IntegrationFamily, Kind } from '../../api/endpoints/integrations'
import { integrationReady, isAbout, missingKeys, secretReady, type ImportDecisions } from '../../lib/importDraft'

type Integration = ImportPlan['integrations'][number]
type Secret = ImportPlan['secrets'][number]

const FAMILIES: { family: IntegrationFamily; title: string; description?: string; icon: 'addons' | 'channels' | 'mcp' }[] = [
    { family: 'addon', title: 'Addons', description: 'From the file. Keys are never in it.', icon: 'addons' },
    { family: 'channel', title: 'Channels', description: 'Each gets its own bot token here.', icon: 'channels' },
    { family: 'mcp', title: 'MCP servers', icon: 'mcp' },
]

type Props = {
    agentName: string
    plan: ImportPlan
    decisions: ImportDecisions
    onDecisions: (next: ImportDecisions) => void
    /** The kinds of every family, for the names of their settings. */
    kinds?: Kind[]
    /** Problems shown after Create was pressed, keyed as the server names them. */
    errors: Record<string, string>
}

/**
 * The sections the file adds to Custom, after Addons' place: its integrations by family, its
 * secrets, and its schedules and triggers. Each section shows only when the file has something for it.
 */
export function ImportSections({ agentName, plan, decisions, onDecisions, kinds, errors }: Props) {
    const [open, setOpen] = useState<{ kind: 'integration'; item: Integration } | { kind: 'secret'; item: Secret }>()
    const refused = (name: string) => Object.keys(errors).some((field) => isAbout(field, name))

    const integrationState = (r: Integration): RequirementState => {
        if (integrationReady(r, decisions.integrations[r.name])) return 'ready'
        return r.family === 'addon' ? 'needs_key' : 'needs_token'
    }
    const setIntegration = (name: string, choice: IntegrationChoice) =>
        onDecisions({ ...decisions, integrations: { ...decisions.integrations, [name]: choice } })

    const timed = [
        ...plan.schedules.map((s) => ({
            key: `s:${s.slug}`,
            icon: 'clock' as const,
            title: s.title,
            detail: 'cron' in s.schedule ? `Schedule · ${s.schedule.cron}` : `Once · ${new Date(s.schedule.at).toLocaleString()}`,
            on: decisions.schedules[s.slug] ?? s.active,
            set: (on: boolean) => onDecisions({ ...decisions, schedules: { ...decisions.schedules, [s.slug]: on } }),
        })),
        ...plan.triggers.map((t) => ({
            key: `t:${t.slug}`,
            icon: 'zap' as const,
            title: t.title,
            detail: t.kind === 'webhook' ? 'Webhook · gets a new address' : `${t.kind[0].toUpperCase()}${t.kind.slice(1)}`,
            on: decisions.triggers[t.slug] ?? t.active,
            set: (on: boolean) => onDecisions({ ...decisions, triggers: { ...decisions.triggers, [t.slug]: on } }),
        })),
    ]

    return (
        <>
            {FAMILIES.map(({ family, title, description, icon }) => {
                const items = plan.integrations.filter((r) => r.family === family)
                if (items.length === 0) return null
                return (
                    <SettingsSection key={family} id={`import-${family}`} title={title} description={description}>
                        <EntryList aria-label={title}>
                            {items.map((r) => (
                                <RequirementRow
                                    key={r.name}
                                    icon={icon}
                                    name={family === 'mcp' ? r.name : (kinds?.find((k) => k.id === r.kind)?.name ?? r.name)}
                                    mono={family === 'mcp'}
                                    purpose={r.purpose}
                                    state={integrationState(r)}
                                    removed={decisions.integrations[r.name]?.action === 'removed'}
                                    refused={refused(r.name)}
                                    onSetUp={() =>
                                        decisions.integrations[r.name]?.action === 'removed'
                                            ? setIntegration(r.name, { action: 'keep' })
                                            : setOpen({ kind: 'integration', item: r })
                                    }
                                />
                            ))}
                        </EntryList>
                        {family === 'channel' && (
                            <p className="type-small text-faint">Remove one from its set-up form if {agentName} shouldn’t have it.</p>
                        )}
                    </SettingsSection>
                )
            })}

            {plan.secrets.length > 0 && (
                <SettingsSection id="import-secrets" title="Secrets" description="Only their names are in the file.">
                    <EntryList aria-label="Secrets">
                        {plan.secrets.map((r) => (
                            <RequirementRow
                                key={r.name}
                                icon="key"
                                name={r.name}
                                mono
                                purpose={r.purpose ?? (r.used_by.length ? `For ${r.used_by.join(', ')}` : undefined)}
                                state={secretReady(r, decisions.secrets[r.name]) ? 'ready' : 'needs_value'}
                                refused={refused(r.name)}
                                setUpLabel="Set value"
                                onSetUp={() => setOpen({ kind: 'secret', item: r })}
                            />
                        ))}
                    </EntryList>
                </SettingsSection>
            )}

            {timed.length > 0 && (
                <SettingsSection id="import-schedules" title="Schedules and triggers" description="On or off as they were when exported.">
                    <EntryList aria-label="Schedules and triggers">
                        {timed.map((t) => (
                            <EntryRow
                                key={t.key}
                                lead={<Icon name={t.icon} />}
                                name={t.title}
                                detail={t.detail}
                                off={!t.on || undefined}
                                action={<Switch aria-label={t.title} checked={t.on} onCheckedChange={t.set} />}
                            />
                        ))}
                    </EntryList>
                </SettingsSection>
            )}

            <IntegrationSetup
                item={open?.kind === 'integration' ? open.item : undefined}
                kind={open?.kind === 'integration' ? kinds?.find((k) => k.id === open.item.kind) : undefined}
                choice={open?.kind === 'integration' ? decisions.integrations[open.item.name] : undefined}
                onClose={() => setOpen(undefined)}
                onSave={(choice) => {
                    if (open?.kind === 'integration') setIntegration(open.item.name, choice)
                    setOpen(undefined)
                }}
            />
            <SecretSetup
                agentName={agentName}
                item={open?.kind === 'secret' ? open.item : undefined}
                value={open?.kind === 'secret' ? (decisions.secrets[open.item.name] as { value?: string } | undefined)?.value : undefined}
                onClose={() => setOpen(undefined)}
                onSave={(value) => {
                    if (open?.kind === 'secret') onDecisions({ ...decisions, secrets: { ...decisions.secrets, [open.item.name]: { action: 'set', value } } })
                    setOpen(undefined)
                }}
            />
        </>
    )
}

/** The words of a setting, from its kind when the kind names it. */
function labelOf(kind: Kind | undefined, path: string): string {
    return kind?.fields.find((f) => f.key === path)?.label ?? path.split('.').pop() ?? path
}

/**
 * An integration's keys, kept with this import only. Its other settings come from the file. The
 * keys it needs are asked; the ones it may have are offered on Edit.
 */
function IntegrationSetup({
    item,
    kind,
    choice,
    onClose,
    onSave,
}: {
    item?: Integration
    kind?: Kind
    choice?: IntegrationChoice
    onClose: () => void
    onSave: (choice: IntegrationChoice) => void
}) {
    const name = item ? (item.family === 'mcp' ? item.name : (kind?.name ?? item.name)) : ''
    return (
        <Dialog open={!!item} title={`Set up ${name}`} confirmLabel="" onConfirm={() => {}} onCancel={onClose} size="form">
            {item && <IntegrationFields key={item.name} item={item} kind={kind} name={name} choice={choice} onClose={onClose} onSave={onSave} />}
        </Dialog>
    )
}

function IntegrationFields({
    item,
    kind,
    name,
    choice,
    onClose,
    onSave,
}: {
    item: Integration
    kind?: Kind
    name: string
    choice?: IntegrationChoice
    onClose: () => void
    onSave: (choice: IntegrationChoice) => void
}) {
    const paths = item.needs.length ? item.needs : missingKeys(item)
    const [keys, setKeys] = useState<Record<string, string>>(() => (choice?.action === 'keep' ? { ...(choice.keys ?? {}) } : {}))
    const [tried, setTried] = useState(false)
    const missing = missingKeys(item).filter((p) => !keys[p])
    return (
        <form
            className="flex flex-col gap-12"
            onSubmit={(e) => {
                e.preventDefault()
                if (missing.length) return setTried(true)
                onSave({ action: 'keep', keys })
            }}
        >
            {paths.length === 0 && <p className="type-small text-muted">Its settings come from the file. Nothing else is needed here.</p>}
            {paths.map((path, i) => (
                <TextField
                    key={path}
                    label={labelOf(kind, path)}
                    type="password"
                    mono
                    autoFocus={i === 0}
                    value={keys[path] ?? ''}
                    onChange={(e) => setKeys({ ...keys, [path]: e.target.value })}
                    invalid={tried && missing.includes(path)}
                    helper={tried && missing.includes(path) ? 'Needed to import it.' : 'Kept on this install only.'}
                />
            ))}
            <div className="flex flex-wrap items-center justify-end gap-8 pt-4">
                <Button variant="danger" className="mr-auto" onClick={() => onSave({ action: 'removed' })}>
                    Remove {name}
                </Button>
                <Button onClick={onClose}>Cancel</Button>
                <Button type="submit" variant="primary">
                    {choice?.action === 'keep' ? 'Save' : 'Add'}
                </Button>
            </div>
        </form>
    )
}

/** A secret's value, kept in the agent's secrets like any other once it is created. */
function SecretSetup({ agentName, item, value, onClose, onSave }: { agentName: string; item?: Secret; value?: string; onClose: () => void; onSave: (value: string) => void }) {
    return (
        <Dialog open={!!item} title={item?.name ?? ''} confirmLabel="" onConfirm={() => {}} onCancel={onClose} size="form">
            {item && <SecretField key={item.name} agentName={agentName} initial={value ?? ''} onClose={onClose} onSave={onSave} />}
        </Dialog>
    )
}

function SecretField({ agentName, initial, onClose, onSave }: { agentName: string; initial: string; onClose: () => void; onSave: (value: string) => void }) {
    const [value, setValue] = useState(initial)
    return (
        <form
            className="flex flex-col gap-12"
            onSubmit={(e) => {
                e.preventDefault()
                onSave(value)
            }}
        >
            <TextField label="Value" type="password" mono autoFocus value={value} onChange={(e) => setValue(e.target.value)} helper={`Kept in ${agentName}’s secrets, like any other.`} />
            <div className="flex items-center justify-end gap-8 pt-4">
                <Button onClick={onClose}>Cancel</Button>
                <Button type="submit" variant="primary" disabled={!value}>
                    Save
                </Button>
            </div>
        </form>
    )
}
