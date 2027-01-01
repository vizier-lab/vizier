import { Select, SettingsFold } from '@vizier/design'
import { useState } from 'react'
import { ACTIVITIES, ACTIVITY_LABEL, activitySummary, type ActivityForm, type ActivityKey, type AgentForm } from '../../../lib/agentForm'
import { useModelInfo } from '../../../lib/catalogue'
import { effortLabel, fitEffort } from '../../../lib/effort'
import { ModelSelect } from '../ModelSelect'
import { EffortSelect } from './EffortSelect'

type Props = {
    form: AgentForm
    errors: Record<string, string>
    set: (patch: Partial<AgentForm>) => void
    open: Record<string, boolean>
    onOpen: (key: string, open: boolean) => void
}

const ABOUT: Record<ActivityKey, string> = {
    learning:
        'With a model or an effort of its own, it reads each chat again at full price instead of reusing what the chat already paid for.',
    scheduled: 'Used by every task run, and by replies inside that run.',
    triggers: 'Used by every run a trigger starts, and by replies inside that run.',
    review: 'Checks what the agent is about to do in a project set to Auto, in your place. A small, fast model is enough.',
}

/** The model and the thinking effort of the work that isn't a chat; each follows the chat until changed. */
export function OtherActivities({ form, errors, set, open, onOpen }: Props) {
    return (
        <div className="flex flex-col gap-6">
            <div className="flex flex-col gap-2 pt-4">
                <h3 className="type-ui-medium text-fg">Other activities</h3>
                <p className="type-small text-faint">Learning covers reflections and dreams.</p>
            </div>
            <div className="flex flex-col">
                {ACTIVITIES.map((key) => (
                    <Activity
                        key={key}
                        name={key}
                        form={form}
                        error={errors[`activity:${key}`]}
                        onChange={(patch) => set({ activities: { ...form.activities, [key]: { ...form.activities[key], ...patch } } })}
                        open={!!open[`activity:${key}`]}
                        onOpen={(o) => onOpen(`activity:${key}`, o)}
                    />
                ))}
            </div>
        </div>
    )
}

type ActivityProps = {
    name: ActivityKey
    form: AgentForm
    error?: string
    onChange: (patch: Partial<ActivityForm>) => void
    open: boolean
    onOpen: (open: boolean) => void
}

function Activity({ name, form, error, onChange, open, onOpen }: ActivityProps) {
    const setting = form.activities[name]
    const saved = !!(setting.provider || setting.model)
    const [other, setOther] = useState(saved)
    const own = other || saved
    const info = useModelInfo(own ? setting.provider : form.provider, own ? setting.model : form.model)
    const chatEffort = fitEffort(form.effort || null, info?.caps.effort ?? [])
    return (
        <SettingsFold label={ACTIVITY_LABEL[name]} summary={activitySummary(setting, own ? info?.name : undefined)} open={open} onOpenChange={onOpen}>
            <div className="grid grid-cols-1 gap-14 sm:grid-cols-2">
                <Select
                    label="Model"
                    options={[
                        { value: 'same', label: 'Same as chat' },
                        { value: 'other', label: 'Another model' },
                    ]}
                    value={own ? 'other' : 'same'}
                    onChange={(v) => {
                        setOther(v === 'other')
                        onChange(v === 'other' ? { provider: form.provider, model: form.model } : { provider: '', model: '' })
                    }}
                />
                <EffortSelect
                    value={setting.effort}
                    model={info}
                    unset={name === 'review' ? 'Low' : own ? 'Model default' : `Same as chat (${chatEffort ? effortLabel(chatEffort) : 'Model default'})`}
                    onChange={(effort) => onChange({ effort })}
                />
            </div>
            {own && <ModelSelect compact provider={setting.provider} model={setting.model} forAgent={form.agentId || undefined} onChange={(c) => onChange({ provider: c.provider, model: c.model })} />}
            {error && <p className="type-small text-failed-text">{error}</p>}
            <p className="max-w-[60ch] type-small text-faint">{ABOUT[name]}</p>
        </SettingsFold>
    )
}
