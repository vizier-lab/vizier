import { EntryList, EntryRow, Icon, IntegrationLogo, LeftOutNote, Notice, PICK_LIMIT, PickSection, SettingsSection, Switch, TextField } from '@vizier/design'
import { useState } from 'react'
import type { ExportPart, ImportPlan } from '../../../api/endpoints/agentFile'
import type { Kind } from '../../../api/endpoints/integrations'
import type { AgentDraft } from '../../../lib/agentDraft'
import { AUTOMATION_GROUPS, CONNECTION_GROUPS, EXPORT_PARTS, type ExportGroup } from '../../../lib/exportChoice'
import { heldParts, leftOutItems, missingPaths, stillMissing, type Entered, type ImportDecisions, type SetUp } from '../../../lib/importDraft'
import { KindFields, kindDefaults } from '../../integrations/AddonForm'
import { ServerFields, serverEntered, serverSettings } from '../../integrations/ServerForm'
import { GROUPS, PARTS } from '../export/groups'
import { ModelSection } from '../settings/ModelSection'
import { importItems, keep, keptOf } from './groups'

type Requirement = ImportPlan['integrations'][number]

/** The id a problem's field is found by, to put the cursor in it. */
export const setupId = (name: string) => `setup-${name}`

const SAYS: Partial<Record<ExportGroup, string>> = {
    schedules: 'Each stays on or off as it was.',
    triggers: 'Each stays on or off as it was. Webhooks get a new address.',
}

type Props = {
    agentName: string
    plan: ImportPlan
    setUp: SetUp
    kinds?: Kind[]
    draft: AgentDraft
    onDraft: (next: AgentDraft) => void
    decisions: ImportDecisions
    onDecisions: (next: ImportDecisions) => void
    /** Problems are pointed out once Continue was pressed or the server refused. */
    problems: Record<string, string>
    onOpenAll: (group: ExportGroup) => void
}

const isAbout = (field: string, name: string) => field === `requirements.${name}` || field.startsWith(`requirements.${name}.`)

/** Whether only keys are missing: the rest of the connection came with the file. */
const onlyKeys = (r: Requirement, kind: Kind | undefined) =>
    missingPaths(r).every((path) => path.includes('.') || kind?.fields.find((f) => f.key === path)?.type === 'secret')

/** What to bring: everything in the file, which all comes along unless it is left out here, and
 * under each thing that is kept what it still needs. */
export function ChooseStep({ agentName, plan, setUp, kinds, draft, onDraft, decisions, onDecisions, problems, onOpenAll }: Props) {
    const [folds, setFolds] = useState<Record<string, boolean>>({})
    const held = heldParts(plan)
    const newer = plan.notes.find((n) => n.kind === 'newer_vizier')
    const left = leftOutItems(plan)
    const written = plan.file.written_at && new Date(plan.file.written_at).toLocaleDateString(undefined, { dateStyle: 'long' })
    const facts = [`Vizier ${plan.file.vizier_version}`, written].filter(Boolean).join(', ')
    const groups = [...CONNECTION_GROUPS, ...AUTOMATION_GROUPS]
    const collections = plan.collections ?? []
    const nothing = held.length === 0 && collections.length === 0 && setUp.secrets.length === 0 && !setUp.model && groups.every((g) => importItems(plan, g).length === 0)
    const problem = (name: string) => Object.entries(problems).find(([field]) => isAbout(field, name))?.[1]
    const enter = (name: string, entered: Entered) => onDecisions({ ...decisions, entered: { ...decisions.entered, [name]: entered } })

    const connections = (group: (typeof CONNECTION_GROUPS)[number]) => {
        const items = importItems(plan, group, kinds)
        if (items.length === 0) return null
        const kept = keptOf(decisions, group)
        const needs = (name: string) => setUp.connections.find((r) => r.name === name)
        // A long group folds to one line, but never hides what still has to be filled in.
        const shown = items.length > PICK_LIMIT ? items.filter((i) => needs(i.id)) : items
        const folded = items.length - shown.length
        const on = items.filter((i) => kept.includes(i.id)).length
        return (
            <SettingsSection key={group} id={`import-${group}`} title={GROUPS[group].title} description="Keys are never in the file.">
                <EntryList aria-label={GROUPS[group].title}>
                    {shown.map((item) => {
                        const r = needs(item.id)
                        const kind = kinds?.find((k) => k.id === r?.kind)
                        const done = !r || stillMissing(r, decisions.entered[r.name]).length === 0
                        const lacks = !r ? undefined : !onlyKeys(r, kind) ? 'Needs its settings' : r.family === 'addon' ? 'Needs its key' : 'Needs its token'
                        const wrong = r && problem(r.name)
                        const keeping = kept.includes(item.id)
                        return [
                            <EntryRow
                                key={item.id}
                                lead={item.lead ?? <IntegrationLogo kind="mcp" size={24} />}
                                name={item.name}
                                detail={r?.purpose ?? item.detail}
                                off={!keeping || undefined}
                                fact={!keeping || !r ? undefined : !done ? lacks : wrong ? 'Refused' : 'Ready'}
                                tone={!keeping || !r ? undefined : wrong ? 'failed' : done ? undefined : 'waiting'}
                                action={<Switch aria-label={item.name} checked={keeping} onCheckedChange={(next) => onDecisions(keep(decisions, group, [item.id], next))} />}
                            />,
                            r && (
                                <li key={`${item.id}:fields`} id={setupId(r.name)} className="flex list-none flex-col gap-12 pr-8 pb-16 pl-48">
                                    <ConnectionFields item={r} kind={kind} entered={decisions.entered[r.name] ?? {}} onEntered={(e) => enter(r.name, e)} />
                                    {wrong && (
                                        <p role="alert" className="type-small text-failed-text">
                                            {done ? wrong : `${wrong} Fill it in, or switch ${r.name} off.`}
                                        </p>
                                    )}
                                </li>
                            ),
                        ]
                    })}
                    {folded > 0 && (
                        <EntryRow
                            name={shown.length ? `${folded} more` : `${folded} ${GROUPS[group].noun[1]}`}
                            detail={items.filter((i) => !needs(i.id)).slice(0, 3).map((i) => i.name).join(', ')}
                            fact={
                                <span className="inline-flex items-center gap-12">
                                    {on === items.length ? 'All included' : on === 0 ? 'None included' : `${on} included`}
                                    <Icon name="chevron-right" size={14} />
                                </span>
                            }
                            onSelect={() => onOpenAll(group)}
                        />
                    )}
                </EntryList>
            </SettingsSection>
        )
    }

    return (
        <>
            {(newer || left.length > 0) && (
                <div className="flex flex-col gap-12 pt-20">
                    {newer && <Notice title={`Made by a newer Vizier (${newer.version})`}>Settings this version doesn’t know are left out.</Notice>}
                    <LeftOutNote agentName={agentName} items={left} />
                </div>
            )}
            {nothing && <p className="pt-24 type-ui-para text-muted">The file holds only {agentName}’s settings, prompt, skills and functions. There is nothing to choose.</p>}
            {setUp.model && (
                <SettingsSection id="import-model" title="Model" description={`${plan.agent.provider} isn’t connected here.`}>
                    <ModelSection form={draft.form} errors={problems} set={(patch) => onDraft({ ...draft, form: { ...draft.form, ...patch } })} open={folds} onOpen={(key, on) => setFolds((f) => ({ ...f, [key]: on }))} />
                </SettingsSection>
            )}
            <PickSection
                title="From the file"
                description={facts}
                noun={['part', 'parts']}
                items={EXPORT_PARTS.filter((p) => held.includes(p)).map((part) => ({ id: part, name: PARTS[part].name, lead: <Icon name={PARTS[part].icon} />, detail: PARTS[part].says(plan.parts[part]!) }))}
                picked={decisions.parts}
                onPick={(part, on) => {
                    const rest = decisions.parts.filter((p) => p !== part)
                    onDecisions({ ...decisions, parts: on ? [...rest, part as ExportPart] : rest })
                }}
            />
            {CONNECTION_GROUPS.map(connections)}
            {AUTOMATION_GROUPS.map((group) => (
                <PickSection
                    key={group}
                    title={GROUPS[group].title}
                    description={SAYS[group]}
                    noun={GROUPS[group].noun}
                    items={importItems(plan, group, kinds)}
                    picked={keptOf(decisions, group)}
                    onPick={(id, on) => onDecisions(keep(decisions, group, [id], on))}
                    onOpenAll={() => onOpenAll(group)}
                />
            ))}
            {collections.length > 0 && (
                <SettingsSection id="import-collections" title="Collections" description="Carried whole with the agent; nothing is added to an existing collection.">
                    <EntryList aria-label="Collections">
                        {collections.map((c) => {
                            const reason =
                                c.state.state === 'unavailable'
                                    ? c.state.reason === 'model_missing'
                                        ? 'Needs another model'
                                        : c.state.reason === 'role_providers'
                                          ? 'Your role cannot make it'
                                          : 'Not allowed by your role'
                                    : undefined
                            const fact = c.state.state === 'here' ? 'Here' : c.state.state === 'will_create' ? 'Will be made' : reason ?? 'Unavailable'
                            return (
                                <EntryRow
                                    key={c.requirement.ref}
                                    name={c.requirement.name}
                                    fact={fact}
                                    tone={c.state.state === 'unavailable' ? 'failed' : undefined}
                                    detail={c.requirement.models.map((m) => m.name).join(', ')}
                                />
                            )
                        })}
                    </EntryList>
                </SettingsSection>
            )}
            {setUp.secrets.length > 0 && (
                <SettingsSection id="import-secrets" title="Secrets" description="Only their names are in the file.">
                    <EntryList aria-label="Secrets to set">
                        {setUp.secrets.map((r) => {
                            const value = decisions.secrets[r.name] ?? ''
                            const wrong = problem(r.name)
                            return [
                                <EntryRow
                                    key={r.name}
                                    lead={<Icon name="key" />}
                                    name={r.name}
                                    mono
                                    detail={r.purpose ?? (r.used_by.length ? `For ${r.used_by.join(', ')}` : undefined)}
                                    fact={value ? 'Ready' : 'Needs a value'}
                                    tone={value ? undefined : wrong ? 'failed' : 'waiting'}
                                />,
                                <li key={`${r.name}:value`} id={setupId(r.name)} className="list-none pr-8 pb-16 pl-48">
                                    <TextField
                                        label={`Value of ${r.name}`}
                                        type="password"
                                        mono
                                        autoComplete="off"
                                        value={value}
                                        invalid={!!wrong}
                                        helper={wrong ? `${wrong} Enter it to go on.` : `Kept in ${draft.form.name || plan.agent.name}’s secrets, like any other.`}
                                        onChange={(e) => onDecisions({ ...decisions, secrets: { ...decisions.secrets, [r.name]: e.target.value } })}
                                    />
                                </li>,
                            ]
                        })}
                    </EntryList>
                </SettingsSection>
            )}
        </>
    )
}

/** What a connection lacks: only its keys, or every field when the file names it and nothing more. */
function ConnectionFields({ item, kind, entered, onEntered }: { item: Requirement; kind?: Kind; entered: Entered; onEntered: (next: Entered) => void }) {
    const whole = !onlyKeys(item, kind)
    if (item.family === 'mcp' && whole) return <ServerSettings item={item} entered={entered} onEntered={onEntered} />
    if (kind && item.family !== 'mcp') {
        const values = entered.settings ?? (whole ? { ...kindDefaults(kind), ...item.settings } : {})
        return <KindFields kind={kind} values={values} only={whole ? undefined : missingPaths(item)} onChange={(key, value) => onEntered({ settings: { ...values, [key]: value } })} />
    }
    return missingPaths(item).map((path) => (
        <TextField
            key={path}
            label={path.split('.').pop()}
            type="password"
            mono
            autoComplete="off"
            value={entered.keys?.[path] ?? ''}
            helper="Kept on this install only."
            onChange={(e) => onEntered({ ...entered, keys: { ...entered.keys, [path]: e.target.value } })}
        />
    ))
}

function ServerSettings({ item, entered, onEntered }: { item: Requirement; entered: Entered; onEntered: (next: Entered) => void }) {
    const from = { ...item.settings, ...entered.settings }
    // Its own state, so a line still being typed isn't tidied away under the cursor.
    const [server, setServer] = useState(() => serverEntered(from, from.transport === 'http' ? 'http' : 'local'))
    return (
        <ServerFields
            value={server}
            // A file that says how the server is reached also says which keys go with it.
            fixed={typeof item.settings.transport === 'string'}
            onChange={(next) => {
                setServer(next)
                onEntered({ settings: serverSettings(next.transport, next) })
            }}
        />
    )
}
