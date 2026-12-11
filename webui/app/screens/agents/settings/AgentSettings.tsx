import { AbilityList, AbilityRow, AbilitySubChoices, MarkdownEditor, SettingsSection, TextField, selfManageSummary } from '@vizier/design'
import type { ReactNode } from 'react'
import { Link } from 'react-router'
import type { Kind } from '../../../api/endpoints/integrations'
import { mayOfferAddon } from '../../../lib/access'
import { missingAddonFields, setSelfManage, selfManageOn, toggleSelfManage, type AgentDraft, type SelfManage } from '../../../lib/agentDraft'
import type { AgentForm } from '../../../lib/agentForm'
import { FaceField } from '../FaceField'
import { ModelsFields } from '../ModelsFields'

/** The sections, in page order; `?tab=` and a problem's link scroll to one by id. */
export const SECTIONS = {
    who: 'who',
    model: 'model',
    abilities: 'abilities',
    addons: 'addons',
    sharing: 'sharing',
    advanced: 'advanced',
    delete: 'delete',
} as const

/** Old tab names land on the section that now holds them. */
export function sectionForTab(tab: string | null): string | undefined {
    switch (tab) {
        case 'config':
        case 'prompt':
            return SECTIONS.who
        case 'models':
            return SECTIONS.model
        case 'sharing':
            return SECTIONS.sharing
        case 'danger':
            return SECTIONS.delete
        default:
            return tab && Object.values(SECTIONS).includes(tab as never) ? tab : undefined
    }
}

/** The section a field's problem is in, to open and scroll to it. */
export function sectionOf(field: string): string {
    if (field === 'name' || field === 'agentId' || field === 'systemPrompt') return SECTIONS.who
    if (field.startsWith('addon:')) return SECTIONS.addons
    if (field === 'promptTimeout' || field === 'toolsTimeout' || field === 'checkpointPercent' || field === 'silentReadPercent') return SECTIONS.advanced
    return SECTIONS.model
}

type Props = {
    mode: 'create' | 'edit'
    draft: AgentDraft
    onDraft: (d: AgentDraft) => void
    errors: Record<string, string>
    /** Edit: the face can be changed only by those who may edit the agent. */
    canChangeFace?: boolean
    /** Self-management can be offered (the person may manage integrations). */
    maySelfManage: boolean
    /** Shown but not changeable: the person may not grant self-management on this agent. */
    selfManageReadOnly?: boolean
    /** Create: the addon kinds and the person's permissions, for the Addons section. */
    kinds?: Kind[]
    permissions?: string[]
    advancedOpen?: boolean
    onAdvancedOpen?: (open: boolean) => void
    /** Edit only. */
    sharing?: ReactNode
    remove?: ReactNode
}

/** Every setting of an agent on one page: Config for one that exists, Custom for a new one. */
export function AgentSettings({ mode, draft, onDraft, errors, canChangeFace = true, maySelfManage, selfManageReadOnly, kinds, permissions = [], advancedOpen, onAdvancedOpen, sharing, remove }: Props) {
    const f = draft.form
    const set = (patch: Partial<AgentForm>) => onDraft({ ...draft, form: { ...f, ...patch } })
    const selfManage = (next: SelfManage) => onDraft({ ...draft, selfManage: next })
    const creating = mode === 'create'

    return (
        <div className="flex flex-col gap-32">
            <SettingsSection id={SECTIONS.who} title="Who it is" description="Its name, its face, and what it is for.">
                <div className="flex items-start gap-16">
                    <FaceField
                        size="xl"
                        agentId={f.agentId || 'new-agent'}
                        profile={f.profile}
                        avatarUrl={f.avatarUrl}
                        disabled={!canChangeFace}
                        onChange={({ profile, avatarUrl }) => set({ profile, avatarUrl })}
                    />
                    <div className="grid min-w-0 flex-1 grid-cols-1 gap-16 sm:grid-cols-2">
                        <TextField
                            label="Name"
                            value={f.name}
                            invalid={!!errors.name}
                            helper={errors.name}
                            autoFocus={creating}
                            onChange={(e) => {
                                const name = e.target.value
                                // The ID follows the name until it is edited by hand.
                                onDraft({ ...draft, form: { ...f, name, agentId: creating && !draft.idEdited ? slug(name) : f.agentId } })
                            }}
                        />
                        <TextField
                            label="Agent ID"
                            mono
                            locked={!creating}
                            readOnly={!creating}
                            value={f.agentId}
                            invalid={!!errors.agentId}
                            helper={errors.agentId ?? (creating ? 'Fixed once it is created.' : undefined)}
                            onChange={(e) => onDraft({ ...draft, idEdited: true, form: { ...f, agentId: e.target.value } })}
                        />
                        <TextField className="sm:col-span-2" label="Description" value={f.description} onChange={(e) => set({ description: e.target.value })} />
                    </div>
                </div>
                {!canChangeFace && <p className="type-small text-faint">Only the agent’s owner can change its face.</p>}
                <div className="flex flex-col gap-6">
                    <span className="type-label text-muted">What it should help with, and how</span>
                    <MarkdownEditor look="compact" value={f.systemPrompt} onChange={(systemPrompt) => set({ systemPrompt })} className="h-320" />
                </div>
            </SettingsSection>

            <SettingsSection id={SECTIONS.model} title="Model" description="What it thinks with, and the models it uses to listen, speak, see, draw and dream.">
                <ModelsFields form={f} errors={errors} set={set} />
            </SettingsSection>

            <SettingsSection id={SECTIONS.abilities} title="What it can do" description={creating ? undefined : 'Addons, channels and MCP servers are on their own pages.'}>
                <AbilityList label="What it can do">
                    {maySelfManage || selfManageReadOnly ? (
                        <AbilityRow
                            label="Change its own connections"
                            checked={selfManageOn(draft.selfManage)}
                            onChange={(on) => selfManage(toggleSelfManage(on))}
                            summary={selfManageOn(draft.selfManage) ? selfManageSummary(draft.selfManage) : undefined}
                            readOnly={selfManageReadOnly}
                            note={selfManageReadOnly ? 'Only someone who may manage this agent’s integrations can change this.' : undefined}
                        >
                            <AbilitySubChoices value={draft.selfManage} readOnly={selfManageReadOnly} onChange={(family, on) => selfManage(setSelfManage(draft.selfManage, family, on))} />
                        </AbilityRow>
                    ) : (
                        <li className="list-none px-8 type-small text-faint">Letting it change its own connections needs a role that may manage integrations.</li>
                    )}
                </AbilityList>
                {!creating && (
                    <p className="type-small text-muted">
                        <Link className="text-fg underline underline-offset-2 hover:text-live" to={`/${f.agentId}/integrations/addons`}>Addons</Link>
                        {' · '}
                        <Link className="text-fg underline underline-offset-2 hover:text-live" to={`/${f.agentId}/integrations/channels`}>Channels</Link>
                        {' · '}
                        <Link className="text-fg underline underline-offset-2 hover:text-live" to={`/${f.agentId}/integrations/mcp`}>MCP servers</Link>
                    </p>
                )}
            </SettingsSection>

            {creating && <AddonsSection draft={draft} onDraft={onDraft} kinds={kinds} permissions={permissions} errors={errors} />}

            {sharing && (
                <SettingsSection id={SECTIONS.sharing} title="Who can use it" description="Saved as soon as you change it, without restarting the agent.">
                    {sharing}
                </SettingsSection>
            )}

            <SettingsSection id={SECTIONS.advanced} title="Advanced" description="Time limits, context handover and group chats." folded open={advancedOpen} onOpenChange={onAdvancedOpen}>
                <div className="grid grid-cols-1 gap-16 sm:grid-cols-3">
                    <TextField label="Prompt timeout" mono value={f.promptTimeout} invalid={!!errors.promptTimeout} helper={errors.promptTimeout ?? 'A turn stops after this long.'} onChange={(e) => set({ promptTimeout: e.target.value })} />
                    <TextField label="Tool timeout" mono value={f.toolsTimeout} invalid={!!errors.toolsTimeout} helper={errors.toolsTimeout ?? 'One tool call.'} onChange={(e) => set({ toolsTimeout: e.target.value })} />
                    <TextField label="Checkpoint threshold" mono suffix="%" inputMode="numeric" value={f.checkpointPercent} invalid={!!errors.checkpointPercent} helper={errors.checkpointPercent ?? 'Hand over to a fresh context at this share of the window.'} onChange={(e) => set({ checkpointPercent: e.target.value })} />
                </div>
                <TextField label="Silent read chance" mono suffix="%" inputMode="numeric" value={f.silentReadPercent} invalid={!!errors.silentReadPercent} helper={errors.silentReadPercent ?? 'How often it joins a group conversation on chat platforms unprompted.'} onChange={(e) => set({ silentReadPercent: e.target.value })} />
            </SettingsSection>

            {remove && (
                <SettingsSection id={SECTIONS.delete} title="Delete" tone="danger" description="Removes it with its memory, tasks, conversations and connections. This can’t be undone.">
                    {remove}
                </SettingsSection>
            )}
        </div>
    )
}

const slug = (name: string) =>
    name
        .trim()
        .toLowerCase()
        .replace(/[^a-z0-9]+/g, '-')
        .replace(/^-|-$/g, '')

/** Custom's addons: every addon this person may add, ticked to add it, with its required settings. */
function AddonsSection({ draft, onDraft, kinds, permissions, errors }: { draft: AgentDraft; onDraft: (d: AgentDraft) => void; kinds?: Kind[]; permissions: string[]; errors: Record<string, string> }) {
    const offered = (kinds ?? []).filter((k) => mayOfferAddon(k, permissions))
    const chosen = (kind: string) => draft.addons.find((a) => a.kind === kind)
    const toggle = (k: Kind, on: boolean) =>
        onDraft({ ...draft, addons: on ? [...draft.addons.filter((a) => a.kind !== k.id), { kind: k.id, name: k.name, settings: {} }] : draft.addons.filter((a) => a.kind !== k.id) })
    const setField = (kind: string, key: string, value: string) =>
        onDraft({ ...draft, addons: draft.addons.map((a) => (a.kind === kind ? { ...a, settings: { ...a.settings, [key]: value } } : a)) })

    return (
        <SettingsSection id={SECTIONS.addons} title="Addons" description="Tools it can use. More can be added later on its Addons page.">
            {!kinds ? (
                <p className="type-small text-faint">Loading the addons…</p>
            ) : offered.length === 0 ? (
                <p className="type-small text-faint">Your role can’t add addons.</p>
            ) : (
                <AbilityList label="Addons">
                    {offered.map((k) => {
                        const addon = chosen(k.id)
                        const required = k.fields.filter((field) => field.required)
                        const missing = addon ? missingAddonFields(k, addon.settings) : []
                        return (
                            <AbilityRow key={k.id} label={k.name} checked={!!addon} onChange={(on) => toggle(k, on)} note={addon && k.warning ? k.warning : k.description}>
                                {addon && required.length > 0 && (
                                    <div className="flex flex-col gap-12">
                                        {required.map((field) => (
                                            <TextField
                                                key={field.key}
                                                label={field.label}
                                                mono
                                                type={field.type === 'secret' || field.type === 'password' ? 'password' : 'text'}
                                                value={String(addon.settings[field.key] ?? field.default ?? '')}
                                                invalid={missing.includes(field.label) && !!errors[`addon:${k.id}`]}
                                                onChange={(e) => setField(k.id, field.key, e.target.value)}
                                            />
                                        ))}
                                    </div>
                                )}
                            </AbilityRow>
                        )
                    })}
                    {Object.entries(errors)
                        .filter(([key]) => key.startsWith('addon:'))
                        .map(([key, message]) => (
                            <li key={key} role="alert" className="list-none px-8 type-small text-failed-text">
                                {message}
                            </li>
                        ))}
                </AbilityList>
            )}
        </SettingsSection>
    )
}
