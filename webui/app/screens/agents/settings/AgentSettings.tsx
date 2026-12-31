import { AbilityList, AbilityRow, AbilitySubChoices, AgentPortrait, Eyebrow, Icon, Select, SettingsFold, SettingsSection, SigilProfilesProvider, TextField, Textarea, selfManageSummary } from '@vizier/design'
import { useEffect, useState, type ReactNode } from 'react'
import { Link } from 'react-router'
import type { Kind } from '../../../api/endpoints/integrations'
import { draftFacts } from '../../../lib/agentFacts'
import { setSelfManage, selfManageOn, toggleSelfManage, type AgentDraft, type SelfManage } from '../../../lib/agentDraft'
import { EMBEDDING_DEFAULT_MODELS, EMBEDDING_PROVIDERS, LOCAL_EMBEDDING_DEFAULT, LOCAL_EMBEDDING_MODELS, type AgentForm } from '../../../lib/agentForm'
import { assetSrc } from '../../../lib/fileUrls'
import { useModelNames } from '../../../lib/modelNames'
import { FaceField } from '../FaceField'
import { MediaProviderSelect } from '../MediaProviderSelect'
import { Abilities } from './Abilities'
import { AddonsSection } from './AddonsSection'
import { ModelSection } from './ModelSection'

/** The sections, in page order; `?tab=` and a problem's link scroll to one by id. */
export const SECTIONS = {
    who: 'who',
    model: 'model',
    abilities: 'abilities',
    addons: 'addons',
    sharing: 'sharing',
    advanced: 'advanced',
    export: 'export',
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

/** The section a field's problem is in, to scroll to it. */
export function sectionOf(field: string): string {
    if (field === 'name' || field === 'agentId' || field === 'systemPrompt') return SECTIONS.who
    if (field.startsWith('addon:')) return SECTIONS.addons
    if (ADVANCED_FIELDS.includes(field)) return SECTIONS.advanced
    if (field === 'ttsSpeed' || field === 'dreamSchedule' || field === 'imageGen') return SECTIONS.abilities
    return SECTIONS.model
}

const ADVANCED_FIELDS = ['promptTimeout', 'toolsTimeout', 'checkpointPercent', 'silentReadPercent', 'embeddingModel']

/** The folded part a field's problem is in, to open it: a fold, or an ability's settings. */
export function foldOf(field: string): string | undefined {
    if (field === 'contextWindow' || field === 'maxTokens' || field === 'vision') return 'limits'
    if (field.startsWith('activity:')) return field
    if (field === 'ttsSpeed') return 'voice'
    if (field === 'dreamSchedule') return 'dream'
    if (field === 'imageGen') return 'draw'
    if (ADVANCED_FIELDS.includes(field)) return 'advanced'
    return undefined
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
    /** Edit: the saved agent's addon kinds, for its preview (the draft holds none on Config). */
    agentAddons?: string[]
    /** The agent's owner's username, for the preview. */
    owner?: string
    /** A fold to open, from `foldOf`; a new value each time it should open again. */
    reveal?: { fold: string; at: number }
    /** Edit only. */
    sharing?: ReactNode
    /** Config's Export section, above Delete. */
    exporting?: ReactNode
    /** Import: the file's connections are chosen and set up in their own steps, so Addons isn't shown. */
    importing?: boolean
    /** Import: what to know about the file's models, under the Model section. */
    modelNote?: ReactNode
    remove?: ReactNode
}

/** Every setting of an agent on one page: Config for one that exists, Custom for a new one. */
export function AgentSettings({ mode, draft, onDraft, errors, canChangeFace = true, maySelfManage, selfManageReadOnly, kinds, permissions = [], agentAddons, owner, reveal, sharing, exporting, importing, modelNote, remove }: Props) {
    const f = draft.form
    const set = (patch: Partial<AgentForm>) => onDraft({ ...draft, form: { ...f, ...patch } })
    const selfManage = (next: SelfManage) => onDraft({ ...draft, selfManage: next })
    const creating = mode === 'create'
    const [open, setOpen] = useState<Record<string, boolean>>({})
    const toggle = (key: string, on: boolean) => setOpen((o) => ({ ...o, [key]: on }))
    useEffect(() => {
        if (reveal) toggle(reveal.fold, true)
    }, [reveal])
    const facts = draftFacts(draft, mode === 'edit' && agentAddons ? agentAddons : draft.addons.map((a) => a.kind))
    const previewId = f.agentId || 'new-agent'
    const previewNames = useModelNames(f.provider, f.model)
    const previewModel = previewNames.label

    return (
        <div className="flex flex-col">
            <SettingsSection id={SECTIONS.who} title="Who it is">
                <div className="@min-[760px]:flex @min-[760px]:items-start @min-[760px]:gap-24">
                    <div className="flex min-w-0 flex-1 flex-col gap-14">
                        <div className="flex items-start gap-20">
                            <div className="pt-20">
                                <FaceField
                                    size="xl"
                                    agentId={f.agentId || 'new-agent'}
                                    profile={f.profile}
                                    avatarUrl={f.avatarUrl}
                                    disabled={!canChangeFace}
                                    onChange={({ profile, avatarUrl }) => set({ profile, avatarUrl })}
                                />
                            </div>
                            <div className="flex min-w-0 flex-1 flex-col gap-14">
                                <div className="grid grid-cols-1 gap-14 sm:grid-cols-2">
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
                                        label="ID"
                                        mono
                                        locked={!creating}
                                        readOnly={!creating}
                                        value={f.agentId}
                                        invalid={!!errors.agentId}
                                        helper={errors.agentId ?? (creating ? 'Follows the name. Fixed once created.' : undefined)}
                                        onChange={(e) => onDraft({ ...draft, idEdited: true, form: { ...f, agentId: e.target.value } })}
                                    />
                                </div>
                                <TextField label="In one line" value={f.description} placeholder="Optional. A short description of the agent." onChange={(e) => set({ description: e.target.value })} />
                            </div>
                        </div>
                        {!canChangeFace && <p className="type-small text-faint">Only the agent’s owner can change its face.</p>}
                        <Textarea
                            label="What should it help you with, and how?"
                            rows={creating ? 4 : 6}
                            value={f.systemPrompt}
                            placeholder="This is its prompt. Optional."
                            invalid={!!errors.systemPrompt}
                            helper={errors.systemPrompt}
                            onChange={(e) => set({ systemPrompt: e.target.value })}
                        />
                    </div>
                    {!importing && (
                        <aside
                            aria-label="Preview"
                            className="mt-20 flex min-w-0 flex-col items-center @min-[760px]:mt-0 @min-[760px]:w-240 @min-[760px]:shrink-0 @min-[760px]:items-start"
                        >
                            <Eyebrow className="mb-8 self-start">Preview</Eyebrow>
                            <SigilProfilesProvider profiles={{ [previewId]: f.profile }}>
                                <AgentPortrait
                                    agentId={previewId}
                                    name={f.name.trim() || 'New agent'}
                                    imageSrc={assetSrc(f.avatarUrl)}
                                    description={f.description.trim() || undefined}
                                    model={previewModel}
                                    owner={owner}
                                    capabilities={facts.capabilities}
                                    managesAgents={facts.managesAgents}
                                />
                            </SigilProfilesProvider>
                        </aside>
                    )}
                </div>
            </SettingsSection>

            <SettingsSection id={SECTIONS.model} title="Model">
                <ModelSection form={f} errors={errors} set={set} open={open} onOpen={toggle} />
                {modelNote && <div className="type-small text-faint empty:hidden">{modelNote}</div>}
            </SettingsSection>

            <SettingsSection id={SECTIONS.abilities} title="What it can do" description="It always remembers, can keep a schedule and learns skills.">
                <AbilityList label="What it can do">
                    <Abilities form={f} errors={errors} set={set} open={open} onOpen={toggle} />
                    {(maySelfManage || selfManageReadOnly) && (
                        <AbilityRow
                            label="Change its own connections"
                            checked={selfManageOn(draft.selfManage)}
                            onChange={(on) => selfManage(toggleSelfManage(on))}
                            summary={selfManageSummary(draft.selfManage)}
                            expanded={!!open.self}
                            onExpandedChange={(o) => toggle('self', o)}
                            readOnly={selfManageReadOnly}
                            note={selfManageReadOnly ? 'Only someone who may manage this agent’s connections can change this.' : undefined}
                        >
                            <AbilitySubChoices value={draft.selfManage} readOnly={selfManageReadOnly} onChange={(family, on) => selfManage(setSelfManage(draft.selfManage, family, on))} />
                        </AbilityRow>
                    )}
                </AbilityList>
                {!creating && (
                    <Link to={`/${f.agentId}/connections/addons`} className="inline-flex w-max items-center gap-4 rounded-xs type-small text-muted hover:text-fg hover:underline hover:underline-offset-2">
                        Web, documents, commands and more are addons
                        <Icon name="chevron-right" size={13} />
                    </Link>
                )}
            </SettingsSection>

            {creating && !importing && (
                <SettingsSection id={SECTIONS.addons} title="Addons" description="Optional. They get their own page once it exists.">
                    <AddonsSection draft={draft} onDraft={onDraft} kinds={kinds} permissions={permissions} errors={errors} />
                </SettingsSection>
            )}

            {sharing && (
                <SettingsSection id={SECTIONS.sharing} title="Who can use it" description="Saved at once.">
                    {sharing}
                </SettingsSection>
            )}

            <SettingsSection id={SECTIONS.advanced} title="Advanced">
                <SettingsFold label="Time limits, long chats, group chats, memory search" open={!!open.advanced} onOpenChange={(o) => toggle('advanced', o)}>
                    <div className="grid grid-cols-1 gap-14 sm:grid-cols-2">
                        <TextField label="Stop a turn after" mono value={f.promptTimeout} invalid={!!errors.promptTimeout} helper={errors.promptTimeout ?? 'One request, with everything it does.'} onChange={(e) => set({ promptTimeout: e.target.value })} />
                        <TextField label="Stop a tool after" mono value={f.toolsTimeout} invalid={!!errors.toolsTimeout} helper={errors.toolsTimeout} onChange={(e) => set({ toolsTimeout: e.target.value })} />
                        <TextField
                            label="Start a fresh context at"
                            mono
                            suffix="%"
                            inputMode="numeric"
                            value={f.checkpointPercent}
                            invalid={!!errors.checkpointPercent}
                            helper={errors.checkpointPercent ?? '% of the context window, with a summary handed over.'}
                            onChange={(e) => set({ checkpointPercent: e.target.value })}
                        />
                        <TextField
                            label="Join group chats unasked"
                            mono
                            suffix="%"
                            inputMode="numeric"
                            value={f.silentReadPercent}
                            invalid={!!errors.silentReadPercent}
                            helper={errors.silentReadPercent ?? '% of messages on chat platforms.'}
                            onChange={(e) => set({ silentReadPercent: e.target.value })}
                        />
                    </div>
                    <MemorySearch form={f} errors={errors} set={set} />
                </SettingsFold>
            </SettingsSection>

            {exporting && (
                <SettingsSection id={SECTIONS.export} title="Export" description="A copy of the agent in a file, to move it or keep it.">
                    {exporting}
                </SettingsSection>
            )}

            {remove}
        </div>
    )
}

/** The list, plus the saved value when it is not in it (an older name stays visible). */
const withCurrent = (list: { value: string; label: string }[], current: string) =>
    current && !list.some((o) => o.value === current) ? [{ value: current, label: current }, ...list] : list

/** Who turns the memory into something searchable, with its model. */
function MemorySearch({ form, errors, set }: { form: AgentForm; errors: Record<string, string>; set: (patch: Partial<AgentForm>) => void }) {
    return (
        <MediaProviderSelect
            label="Memory is searched with"
            grid="grid grid-cols-1 gap-14 sm:grid-cols-2"
            values={EMBEDDING_PROVIDERS}
            value={form.embeddingProvider}
            onChange={(embeddingProvider) => set({ embeddingProvider, embeddingModel: '' })}
        >
            {form.embeddingProvider === 'local' ? (
                <Select
                    label="Model"
                    mono
                    options={[{ value: '', label: LOCAL_EMBEDDING_DEFAULT }, ...withCurrent(LOCAL_EMBEDDING_MODELS, form.embeddingModel)]}
                    value={form.embeddingModel}
                    invalid={!!errors.embeddingModel}
                    helper={errors.embeddingModel ?? 'Changing this or its model indexes the memory again.'}
                    onChange={(embeddingModel) => set({ embeddingModel })}
                />
            ) : (
                <TextField
                    label="Model"
                    mono
                    value={form.embeddingModel}
                    invalid={!!errors.embeddingModel}
                    placeholder={EMBEDDING_DEFAULT_MODELS[form.embeddingProvider] ?? 'Model name'}
                    helper={errors.embeddingModel ?? (form.embeddingProvider === 'bedrock' ? 'Empty uses Titan Text Embeddings V2.' : form.embeddingProvider === 'byteplus_agent_plan' ? 'Empty uses Skylark Embedding Vision.' : 'Changing this or its model indexes the memory again.')}
                    onChange={(e) => set({ embeddingModel: e.target.value })}
                />
            )}
        </MediaProviderSelect>
    )
}

const slug = (name: string) =>
    name
        .trim()
        .toLowerCase()
        .replace(/[^a-z0-9]+/g, '-')
        .replace(/^-|-$/g, '')

