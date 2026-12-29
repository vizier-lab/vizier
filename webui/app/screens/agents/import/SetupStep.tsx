import { EntryList, EntryRow, Icon, IntegrationLogo, SettingsSection, TextField } from '@vizier/design'
import { useState } from 'react'
import type { ImportPlan } from '../../../api/endpoints/agentFile'
import type { Kind } from '../../../api/endpoints/integrations'
import type { AgentDraft } from '../../../lib/agentDraft'
import { missingPaths, stillMissing, type Entered, type ImportDecisions, type SetUp } from '../../../lib/importDraft'
import { KindFields, kindDefaults } from '../../integrations/AddonForm'
import { ServerFields, serverEntered, serverSettings } from '../../integrations/ServerForm'
import { ModelSection } from '../settings/ModelSection'

type Requirement = ImportPlan['integrations'][number]

type Props = {
    plan: ImportPlan
    setUp: SetUp
    kinds?: Kind[]
    draft: AgentDraft
    onDraft: (next: AgentDraft) => void
    decisions: ImportDecisions
    onDecisions: (next: ImportDecisions) => void
    /** The rows open, by requirement name. */
    open: string[]
    onOpen: (name: string, on: boolean) => void
    /** Problems are pointed out once Continue was pressed or the server refused. */
    problems: Record<string, string>
}

const isAbout = (field: string, name: string) => field === `requirements.${name}` || field.startsWith(`requirements.${name}.`)

/** Whether only keys are missing: the rest of the connection came with the file. */
const onlyKeys = (r: Requirement, kind: Kind | undefined) =>
    missingPaths(r).every((path) => path.includes('.') || kind?.fields.find((f) => f.key === path)?.type === 'secret')

/** Set up: only what still needs something here. */
export function SetupStep({ plan, setUp, kinds, draft, onDraft, decisions, onDecisions, open, onOpen, problems }: Props) {
    const [folds, setFolds] = useState<Record<string, boolean>>({})
    const [ready, setReady] = useState(false)
    const problem = (name: string) => Object.entries(problems).find(([field]) => isAbout(field, name))?.[1]
    const enter = (name: string, entered: Entered) => onDecisions({ ...decisions, entered: { ...decisions.entered, [name]: entered } })
    return (
        <>
            {setUp.model && (
                <SettingsSection id="import-model" title="Model" description={`${plan.agent.provider} isn’t connected here.`}>
                    <ModelSection form={draft.form} errors={problems} set={(patch) => onDraft({ ...draft, form: { ...draft.form, ...patch } })} open={folds} onOpen={(key, on) => setFolds((f) => ({ ...f, [key]: on }))} />
                </SettingsSection>
            )}
            {setUp.connections.length > 0 && (
                <SettingsSection id="import-connections" title="Connections" description="Keys are never in the file.">
                    <EntryList aria-label="Connections to set up">
                        {setUp.connections.map((r) => {
                            const kind = kinds?.find((k) => k.id === r.kind)
                            const done = stillMissing(r, decisions.entered[r.name]).length === 0
                            const needs = !onlyKeys(r, kind) ? 'Needs its settings' : r.family === 'addon' ? 'Needs its key' : 'Needs its token'
                            const wrong = problem(r.name)
                            return (
                                <EntryRow
                                    key={r.name}
                                    lead={<IntegrationLogo kind={r.kind} size={24} />}
                                    name={r.name}
                                    detail={r.purpose ?? (r.enabled ? undefined : 'Switched off')}
                                    fact={!done ? needs : wrong ? 'Refused' : 'Ready'}
                                    tone={wrong ? 'failed' : done ? undefined : 'waiting'}
                                    open={open.includes(r.name)}
                                    onOpenChange={(on) => onOpen(r.name, on)}
                                >
                                    {wrong && done && (
                                        <p role="alert" className="type-small text-failed-text">
                                            {wrong}
                                        </p>
                                    )}
                                    <ConnectionFields item={r} kind={kind} entered={decisions.entered[r.name] ?? {}} onEntered={(e) => enter(r.name, e)} />
                                </EntryRow>
                            )
                        })}
                    </EntryList>
                </SettingsSection>
            )}
            {(plan.collections ?? []).length > 0 && (
                <SettingsSection id="import-collections" title="Collections" description="Carried whole with the agent; nothing is added to an existing collection.">
                    <EntryList aria-label="Collections">
                        {(plan.collections ?? []).map((c) => {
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
                            return (
                                <EntryRow
                                    key={r.name}
                                    lead={<Icon name="key" />}
                                    name={r.name}
                                    mono
                                    detail={r.purpose ?? (r.used_by.length ? `For ${r.used_by.join(', ')}` : undefined)}
                                    fact={value ? 'Ready' : 'Needs a value'}
                                    tone={value ? undefined : wrong ? 'failed' : 'waiting'}
                                    open={open.includes(r.name)}
                                    onOpenChange={(on) => onOpen(r.name, on)}
                                >
                                    <TextField
                                        label="Value"
                                        type="password"
                                        mono
                                        autoComplete="off"
                                        value={value}
                                        invalid={!!wrong && !value}
                                        helper={`Kept in ${draft.form.name || plan.agent.name}’s secrets, like any other.`}
                                        onChange={(e) => onDecisions({ ...decisions, secrets: { ...decisions.secrets, [r.name]: e.target.value } })}
                                    />
                                </EntryRow>
                            )
                        })}
                    </EntryList>
                </SettingsSection>
            )}
            {setUp.ready.length > 0 && (
                <SettingsSection title="Ready">
                    <EntryList aria-label="Ready">
                        <EntryRow
                            name={setUp.ready.length === 1 ? '1 connection' : `${setUp.ready.length} connections`}
                            detail={ready ? undefined : setUp.ready.slice(0, 5).map((r) => r.name).join(', ')}
                            open={ready}
                            onOpenChange={setReady}
                        >
                            <p className="type-small break-words text-muted">{setUp.ready.map((r) => r.name).join(', ')}</p>
                        </EntryRow>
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
