import { EmptyState, Radio, Select, SettingsFold, Skeleton, SwitchRow, Textarea, TextField } from '@vizier/design'
import { useEffect, useState } from 'react'
import { useNavigate, useParams, useSearchParams } from 'react-router'
import { ApiError } from '../api/client'
import { createTrigger, getTrigger, updateTrigger, type Trigger, type TriggerInput, type TriggerKind } from '../api/endpoints/triggers'
import { canManageTriggers, canPublishWebhooks, useAgentAllows } from '../lib/access'
import { useCarry, useReturnTo } from '../lib/returnTo'
import { slugOf } from '../lib/tasks'
import { fieldValues, holdSecret, kindOf, missingFields, settingsFrom, wholeNumber, type FieldValues } from '../lib/triggers'
import { ModelSelect } from '../screens/agents/ModelSelect'
import { FormBar, Section, Sections } from '../screens/shared/Entries'
import { PageFrame } from '../screens/shared/PageFrame'
import { KindFields } from '../screens/triggers/KindFields'
import { NoLimitWarning } from '../screens/triggers/NoLimitWarning'
import { useTriggerKinds } from '../screens/triggers/useTrigger'
import { useAgents } from '../stores/agents'
import { toast } from '../stores/toasts'
import { useTriggers } from '../stores/triggers'

/** What a trigger may be called. */
const NAME = /^[a-z0-9_-]{1,64}$/

export default function TriggerEditRoute() {
    const { agentId = '', slug = '' } = useParams()
    const kinds = useTriggerKinds()
    const agent = useAgents((s) => s.agents.find((a) => a.agent_id === agentId))
    const creating = slug === 'new'
    const [trigger, setTrigger] = useState<Trigger | null>(null)
    const back = useReturnTo(`/${agentId}/triggers`)

    useEffect(() => {
        setTrigger(null)
        if (creating) return
        getTrigger(agentId, slug).then(setTrigger, (e) => toast.error("Couldn't load the trigger", e.message))
    }, [agentId, slug, creating])

    const title = creating ? 'New trigger' : 'Edit trigger'
    if (agent && !canManageTriggers(agent)) {
        return (
            <PageFrame title={title} back={{ href: back, label: 'Triggers' }}>
                <EmptyState kind="error" title="You may not change triggers" message="Ask someone who manages this agent’s triggers." />
            </PageFrame>
        )
    }
    if (!agent || !kinds || (!creating && !trigger)) {
        return (
            <PageFrame title={title} back={{ href: back, label: 'Triggers' }} width="column">
                <Skeleton variant="form" />
            </PageFrame>
        )
    }
    return <TriggerForm key={`${agentId}/${slug}`} agentId={agentId} kinds={kinds} trigger={trigger} publishes={canPublishWebhooks(agent)} />
}

type Draft = {
    kind: string
    title: string
    slug: string
    instruction: string
    values: FieldValues
    triage: boolean
    criteria: string
    provider: string
    model: string
    calls: string
    summary: string
    limited: boolean
    limit: string
    cooldown: string
    overlap: 'wait' | 'drop'
}

function startingDraft(kinds: TriggerKind[], t: Trigger | null, asked: string | null, publishes: boolean): Draft {
    const usable = kinds.filter((k) => publishes || !k.public)
    const kind = t ? kindOf(kinds, t.kind) : (usable.find((k) => k.id === asked) ?? usable[0])
    return {
        kind: t?.kind ?? kind?.id ?? '',
        title: t?.title ?? '',
        slug: t?.slug ?? '',
        instruction: t?.instruction ?? '',
        values: fieldValues(kind?.listing.fields ?? [], t?.settings),
        triage: !!t?.triage,
        criteria: t?.triage?.criteria ?? '',
        provider: t?.triage?.provider ?? '',
        model: t?.triage?.model ?? '',
        calls: String(t?.triage?.calls_per_hour ?? 200),
        summary: String(t ? (t.summary_hours ?? 0) : 5),
        limited: t ? t.hourly_limit !== null : true,
        limit: String(t?.hourly_limit ?? 20),
        cooldown: String(t?.cooldown_secs ?? 0),
        overlap: t?.overlap ?? 'wait',
    }
}

/** What a draft says, as the server takes it. */
function inputOf(d: Draft, kind: TriggerKind | undefined, saved: Record<string, unknown>): TriggerInput {
    return {
        title: d.title.trim(),
        instruction: d.instruction.trim(),
        settings: settingsFrom(kind?.listing.fields ?? [], d.values, saved),
        triage: d.triage
            ? { criteria: d.criteria.trim(), provider: d.provider || null, model: d.model || null, calls_per_hour: wholeNumber(d.calls) ?? 0 }
            : null,
        summary_hours: Number(d.summary) || null,
        hourly_limit: d.limited ? (wholeNumber(d.limit) ?? 0) : null,
        cooldown_secs: wholeNumber(d.cooldown) ?? 0,
        overlap: d.overlap,
    }
}

function TriggerForm({ agentId, kinds, trigger, publishes }: { agentId: string; kinds: TriggerKind[]; trigger: Trigger | null; publishes: boolean }) {
    const navigate = useNavigate()
    const carry = useCarry()
    const fromList = useReturnTo(`/${agentId}/triggers`)
    const [params] = useSearchParams()
    const choosesModel = useAgentAllows(agentId, 'override_model')
    const creating = !trigger
    const [start] = useState(() => startingDraft(kinds, trigger, params.get('kind'), publishes))
    const [d, setDraft] = useState(start)
    const [busy, setBusy] = useState(false)
    const [error, setError] = useState<string>()
    const [naming, setNaming] = useState(false)
    const set = (patch: Partial<Draft>) => setDraft((prev) => ({ ...prev, ...patch }))

    const kind = kindOf(kinds, d.kind)
    const fields = kind?.listing.fields ?? []
    const slug = creating ? d.slug || slugOf(d.title) : trigger.slug
    // One an agent made may wait for its model until it is approved.
    const needsModel = d.triage && !trigger?.awaiting_approval && !(d.provider && d.model)
    const problem = !kind
        ? 'Choose a kind.'
        : !d.title.trim() || !d.instruction.trim()
          ? 'It needs a title and what to do.'
          : creating && !NAME.test(slug)
            ? 'The name may use lowercase letters, digits, - and _.'
            : missingFields(fields, d.values).length
              ? `Fill in ${missingFields(fields, d.values)[0].label.toLowerCase()}.`
              : d.triage && !d.criteria.trim()
                ? 'Triage needs to know what counts as important.'
                : needsModel
                  ? choosesModel
                      ? 'Choose a model for triage.'
                      : 'Triage needs a model, and you may not choose models.'
                  : undefined
    const back = creating ? fromList : `/${agentId}/triggers/${encodeURIComponent(trigger.slug)}`
    const leave = () => navigate(back, { state: creating ? undefined : carry })

    const chooseKind = (id: string) => {
        const next = kindOf(kinds, id)
        set({ kind: id, values: fieldValues(next?.listing.fields ?? []) })
    }

    const submit = async () => {
        if (problem || busy) return
        setBusy(true)
        setError(undefined)
        const input = inputOf(d, kind, trigger?.settings ?? {})
        try {
            if (creating) {
                const made = await createTrigger(agentId, { ...input, slug, kind: d.kind })
                if (made.secret) holdSecret(agentId, slug, made.secret)
            } else {
                // Only what changed: a field sent unchanged is still checked as a change.
                const before = inputOf(start, kind, trigger.settings)
                const changed = Object.fromEntries(
                    Object.entries(input).filter(([k, v]) => JSON.stringify(v) !== JSON.stringify(before[k as keyof TriggerInput]))
                ) as TriggerInput
                await updateTrigger(agentId, trigger.slug, changed)
            }
            useTriggers.getState().changed(agentId)
            toast.success(creating ? 'Trigger created' : 'Trigger saved')
            navigate(`/${agentId}/triggers/${encodeURIComponent(slug)}`, { state: carry, replace: true })
        } catch (e) {
            setError(e instanceof ApiError || e instanceof Error ? e.message : 'Something went wrong')
        } finally {
            setBusy(false)
        }
    }

    const summaries = ['0', '1', '5', '12', '24', ...(['0', '1', '5', '12', '24'].includes(start.summary) ? [] : [start.summary])]
    const everyLabel = (h: string) => (h === '0' ? 'Off' : h === '1' ? 'Every hour' : `Every ${h} hours`)
    const badName = creating && d.title.trim() !== '' && !NAME.test(slug)
    const startsIt = (
        <Section title="What starts it" description={creating || !kind ? undefined : `${kind.listing.description}.`}>
            {creating && (
                <fieldset className="flex flex-col gap-12">
                    <legend className="sr-only">Kind</legend>
                    {kinds.map((k) => (
                        <div key={k.id} className="flex flex-col gap-2">
                            <Radio name="kind" label={k.listing.name} checked={d.kind === k.id} disabled={k.public && !publishes} onChange={() => chooseKind(k.id)} />
                            <p className="pl-24 type-small text-muted">
                                {k.listing.description}.{k.public && !publishes && ' You may not open public webhooks on this agent.'}
                            </p>
                        </div>
                    ))}
                </fieldset>
            )}
            {kind && <KindFields key={kind.id} fields={fields} values={d.values} saved={trigger?.settings} onChange={(key, value) => setDraft((prev) => ({ ...prev, values: { ...prev.values, [key]: value } }))} />}
        </Section>
    )

    return (
        <PageFrame width="column" back={{ href: back, label: creating ? 'Triggers' : trigger.title, state: creating ? undefined : carry }} title={creating ? 'New trigger' : `Edit ${trigger.title}`}>
            <form
                className="flex flex-1 flex-col"
                onSubmit={(e) => {
                    e.preventDefault()
                    void submit()
                }}
            >
                <Sections>
                    {creating && startsIt}
                    <Section title="What it does">
                        <TextField label="Title" value={d.title} onChange={(e) => set({ title: e.target.value })} autoFocus={creating} />
                        <Textarea label="What to do when it fires" rows={5} value={d.instruction} onChange={(e) => set({ instruction: e.target.value })} />
                    </Section>
                    {!creating && startsIt}
                    <Section title="Optional">
                        <div className="-my-8 flex flex-col">
                            <SettingsFold label="Judge each event first" summary={d.triage ? 'On' : 'Off'} defaultOpen={start.triage && needsModel}>
                                <SwitchRow label="Judge each event first" helper="A model decides which events are worth a run. Without it, every event counts." checked={d.triage} onCheckedChange={(triage) => set({ triage })} />
                                {d.triage && (
                                    <>
                                        <Textarea label="What counts as important" rows={3} value={d.criteria} onChange={(e) => set({ criteria: e.target.value })} />
                                        {choosesModel ? (
                                            <ModelSelect compact provider={d.provider} model={d.model} onChange={(c) => set({ provider: c.provider, model: c.model })} />
                                        ) : (
                                            <p className="type-small text-muted">{d.model ? `Judged by ${d.provider} / ${d.model}. ` : ''}Choosing a model needs the model permission.</p>
                                        )}
                                        <TextField label="Calls per hour" mono inputMode="numeric" className="max-w-180" value={d.calls} onChange={(e) => set({ calls: e.target.value })} />
                                    </>
                                )}
                            </SettingsFold>
                            <SettingsFold label="Limits" summary={d.limited ? `${d.limit || 0} runs an hour` : 'No run limit'}>
                                <SwitchRow label="Limit runs per hour" checked={d.limited} onCheckedChange={(limited) => set({ limited })} />
                                <div className="grid grid-cols-1 gap-14 sm:grid-cols-2">
                                    <TextField label="Runs per hour" mono inputMode="numeric" disabled={!d.limited} value={d.limited ? d.limit : ''} onChange={(e) => set({ limit: e.target.value })} />
                                    <TextField label="Cooldown" mono inputMode="numeric" suffix="s" value={d.cooldown} onChange={(e) => set({ cooldown: e.target.value })} />
                                </div>
                                <Select
                                    label="While a run is going"
                                    value={d.overlap}
                                    options={[
                                        { value: 'wait', label: 'Events wait' },
                                        { value: 'drop', label: 'Events are dropped' },
                                    ]}
                                    onChange={(overlap) => set({ overlap })}
                                />
                                <NoLimitWarning limit={d.limited ? 1 : null} />
                            </SettingsFold>
                            <SettingsFold label="Quiet summary" summary={everyLabel(d.summary)}>
                                <Select label="How often" value={d.summary} options={summaries.map((h) => ({ value: h, label: everyLabel(h) }))} onChange={(summary) => set({ summary })} />
                            </SettingsFold>
                            {creating && (
                                // A title with no letters a name can use leaves the name to be typed.
                                <SettingsFold label="Name" summary={slug || 'From the title'} open={badName || naming} onOpenChange={setNaming}>
                                    <TextField label="Name" mono value={d.slug} placeholder={slugOf(d.title)} helper="Fixed once the trigger exists." invalid={badName} onChange={(e) => (set({ slug: e.target.value }), setNaming(true))} />
                                </SettingsFold>
                            )}
                        </div>
                    </Section>
                </Sections>
                <FormBar
                    message={problem ?? (creating ? (kind?.public ? 'Its address and secret are shown once it exists.' : 'It starts as soon as it is created.') : 'Applies from the next event.')}
                    saveLabel={creating ? 'Create trigger' : 'Save'}
                    saving={busy}
                    disabled={!!problem}
                    error={error}
                    onSave={() => void submit()}
                    onDiscard={leave}
                />
            </form>
        </PageFrame>
    )
}
