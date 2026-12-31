import { Button, ChoiceList, ChoicePick, EntryList, EntryRow, Icon, IconButton, Picker, Sigil } from '@vizier/design'
import { useEffect, useRef, useState } from 'react'
import { checkPolicy, setInstallKind, setPolicy, updateGlobalServer, type ConnectionPolicy, type PolicyCheck, type PolicySubject } from '../../../api/endpoints/installIntegrations'
import type { KindField } from '../../../api/endpoints/integrations'
import { AVAILABILITY, HOLDS, effectText, entered, hold, toPolicy, type Hold, type PolicyEntered } from '../../../lib/policy'
import { assetSrc } from '../../../lib/fileUrls'
import { useAgents } from '../../../stores/agents'
import { AddonField } from '../../integrations/AddonForm'
import { FormBar, Section, Sections } from '../../shared/Entries'

const CHECK_MS = 300

type Props = {
    subject: PolicySubject
    name: string
    /** Allowed on this install at all. */
    on: boolean
    policy: ConnectionPolicy
    /** An addon's settings. A global server's are its own. */
    fields?: KindField[]
    /** What a person should know before requiring it. */
    requiredNote?: string
    children?: React.ReactNode
    onSaved: () => Promise<void> | void
}

/** Who has an addon or a global server, and who decides each of its settings. */
export function PolicyForm({ subject, name, on, policy, fields = [], requiredNote, children, onSaved }: Props) {
    const [form, setForm] = useState<PolicyEntered>(() => entered(policy, on))
    const [check, setCheck] = useState<PolicyCheck>()
    const [saving, setSaving] = useState(false)
    const [error, setError] = useState<string>()
    const change = (next: Partial<PolicyEntered>) => {
        setError(undefined)
        setForm((f) => ({ ...f, ...next }))
    }

    const changed = JSON.stringify(form) !== JSON.stringify(entered(policy, on))
    const body = toPolicy(policy, form)
    const key = JSON.stringify(body)
    const newest = useRef(0)
    // Which settings are locked with a shared key, and how many agents this reaches, is the server's to say.
    useEffect(() => {
        const mine = ++newest.current
        const timer = setTimeout(() => {
            checkPolicy(subject, JSON.parse(key) as ConnectionPolicy).then(
                (c) => mine === newest.current && setCheck(c),
                () => mine === newest.current && setCheck(undefined)
            )
        }, CHECK_MS)
        return () => clearTimeout(timer)
    }, [key, subject.kind, subject.id]) // eslint-disable-line react-hooks/exhaustive-deps

    const reaches = form.availability === 'default' || form.availability === 'required'
    const nobody = reaches && form.who === 'chosen' && form.agents.length === 0
    const turn = (enabled: boolean) => (subject.kind === 'addon' ? setInstallKind(subject.id, enabled) : updateGlobalServer(subject.id, { enabled }))

    const save = async () => {
        setSaving(true)
        setError(undefined)
        try {
            // What is required can't be off, so it is lifted before turning off and set after turning on.
            if (form.availability !== 'off' && !on) await turn(true)
            await setPolicy(subject, body)
            if (form.availability === 'off' && on) await turn(false)
            await onSaved()
        } catch (e) {
            setError(e instanceof Error ? e.message : 'It could not be saved.')
        } finally {
            setSaving(false)
        }
    }

    const names = check?.names_in_the_way ?? 0
    return (
        <>
            <Sections>
                <Section title="Availability" description="Applies from each agent’s next turn.">
                    <ChoiceList label="Availability" value={form.availability} options={AVAILABILITY} onChange={(availability) => change({ availability })} className="-mx-10 -mt-8" />
                    {form.availability === 'required' && requiredNote && <p className="mt-8 type-small-para text-retrying">{requiredNote}</p>}
                    {names > 0 && (
                        <p role="alert" className="mt-8 type-small-para text-retrying">
                            {names === 1 ? '1 agent has a server' : `${names} agents have servers`} of their own called “{name}”.{' '}
                            {form.availability === 'required' ? 'Rename those before requiring this one, or make it on by default.' : 'Those keep their own.'}
                        </p>
                    )}
                </Section>
                {reaches && (
                    <Section title="Agents">
                        <WhichAgents form={form} onChange={change} />
                    </Section>
                )}
                {fields.length > 0 && (
                    <Section title="Settings" description="Fill one in for everyone, or leave it to each owner.">
                        <div className="flex flex-col gap-24">
                            {fields.map((field) => (
                                <HeldField
                                    key={field.key}
                                    field={field}
                                    held={form.settings[field.key]}
                                    withKey={!!check?.locked.includes(field.key) && form.settings[field.key]?.hold !== 'locked'}
                                    onChange={(by, value) => change({ settings: hold(form.settings, field, by, value) })}
                                />
                            ))}
                        </div>
                    </Section>
                )}
                {children}
            </Sections>
            {changed && (
                <FormBar
                    message={nobody ? 'Choose at least one agent.' : (check?.problem ?? effectText(form, check?.agents_covered, check?.agents_gained))}
                    discardLabel="Discard"
                    disabled={nobody || !!check?.problem}
                    saving={saving}
                    error={error}
                    onSave={() => void save()}
                    onDiscard={() => {
                        setError(undefined)
                        setForm(entered(policy, on))
                    }}
                />
            )}
        </>
    )
}

function WhichAgents({ form, onChange }: { form: PolicyEntered; onChange: (next: Partial<PolicyEntered>) => void }) {
    const agents = useAgents((s) => s.agents)
    const [query, setQuery] = useState('')
    const chosen = form.agents.map((id) => agents.find((a) => a.agent_id === id) ?? { agent_id: id, name: id })
    const words = query.trim().toLowerCase()
    const found = agents.filter((a) => `${a.name} ${a.owner_username ?? ''}`.toLowerCase().includes(words)).sort((a, b) => a.name.localeCompare(b.name))
    const face = (a: { agent_id: string; avatar_url?: string }) => <Sigil agentId={a.agent_id} size="xs" image={assetSrc(a.avatar_url)} />
    return (
        <>
            <ChoiceList
                label="Which agents"
                className="-mx-10 -mt-8"
                value={form.who}
                options={[
                    { value: 'all', label: 'All agents', hint: 'Those there are now, and every new one' },
                    { value: 'chosen', label: 'Chosen agents', hint: 'The rest can still add it themselves' },
                ]}
                onChange={(who) => onChange({ who })}
            />
            {form.who === 'chosen' && (
                <div className="mt-8 flex flex-col items-start gap-8">
                    {chosen.length > 0 && (
                        <EntryList aria-label="Chosen agents" className="w-full">
                            {chosen.map((a) => (
                                <EntryRow
                                    key={a.agent_id}
                                    lead={face(a)}
                                    name={a.name}
                                    action={<IconButton variant="ghost" size="sm" icon="close" aria-label={`Take ${a.name} out`} onClick={() => onChange({ agents: form.agents.filter((id) => id !== a.agent_id) })} />}
                                />
                            ))}
                        </EntryList>
                    )}
                    <Picker
                        label="Agents"
                        sheet="Choose agents"
                        stayOpen
                        trigger={
                            <Button size="sm" icon="plus">
                                Choose agents
                            </Button>
                        }
                        search={{ placeholder: 'Find an agent', value: query, onChange: setQuery, total: agents.length, autoFocus: true }}
                        sections={[{ items: found }]}
                        getKey={(a) => a.agent_id}
                        onSelect={(a) => onChange({ agents: form.agents.includes(a.agent_id) ? form.agents.filter((id) => id !== a.agent_id) : [...form.agents, a.agent_id] })}
                        renderItem={(a) => (
                            <span className="flex w-full items-center gap-10 px-8">
                                {face(a)}
                                <span className="min-w-0 flex-1 truncate type-ui text-fg">{a.name}</span>
                                {a.owner_username && <span className="type-small text-faint">{a.owner_username}</span>}
                                {form.agents.includes(a.agent_id) && <Icon name="check" size={14} title="Chosen" />}
                            </span>
                        )}
                        empty="No agent matched."
                    />
                </div>
            )}
        </>
    )
}

type HeldProps = {
    field: KindField
    held?: { hold: 'default' | 'locked'; value: unknown }
    /** Locked because a shared secret is sent there. */
    withKey: boolean
    onChange: (by: Hold, value?: unknown) => void
}

function HeldField({ field, held, withKey, onChange }: HeldProps) {
    const secret = field.type === 'secret' || field.type === 'secret_map'
    const shown = !!held || withKey
    // The field says its own name, except a switch, which has the pick where its toggle would be.
    const named = shown && field.type !== 'bool'
    return (
        <div className="relative flex flex-col gap-8">
            <div className={named ? 'absolute top-0 right-0 z-10' : 'flex min-h-29 items-center justify-between gap-12'}>
                {!named && <span className="type-ui-medium text-fg">{field.label}</span>}
                {withKey ? (
                    <span className="flex items-center gap-6 type-small text-muted">
                        <Icon name="lock" size={12} />
                        Locked with the key
                    </span>
                ) : (
                    <ChoicePick label={`Who decides ${field.label}`} value={held?.hold ?? 'agent'} options={HOLDS} onChange={(by) => onChange(by)} />
                )}
            </div>
            {shown ? (
                <div className={named ? 'pt-12' : undefined}>
                    <AddonField
                        field={{ ...field, required: false, label: named ? field.label : 'On' }}
                        locked={false}
                        value={held?.value ?? field.default}
                        stored={undefined}
                        onChange={(value) => onChange(held?.hold ?? 'locked', value)}
                    />
                </div>
            ) : (
                <p className="type-small text-faint">Each owner sets their own.</p>
            )}
            {held && secret && <p className="type-small text-muted">Use a global secret. Owners see that it is managed by an administrator, never which secret it is.</p>}
            {withKey && <p className="type-small text-muted">The key is sent here, so owners can’t change it while the key is shared.</p>}
        </div>
    )
}
