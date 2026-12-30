import { Select, SettingsFold, TextField } from '@vizier/design'
import { useRef, useState } from 'react'
import type { ModelSummary } from '../../../api/endpoints/catalogue'
import { modelLimits, refilledLimits, type AgentForm } from '../../../lib/agentForm'
import { useModelInfo } from '../../../lib/catalogue'
import { ModelSelect } from '../ModelSelect'
import { EffortSelect } from './EffortSelect'
import { OtherActivities } from './OtherActivities'

type Props = {
    form: AgentForm
    errors: Record<string, string>
    set: (patch: Partial<AgentForm>) => void
    /** Which folds are open. */
    open: Record<string, boolean>
    onOpen: (key: string, open: boolean) => void
}

const OWN = 'own'
const OTHER = 'other'

/** The chat model and how hard it thinks, then folded under it its limits, who reads pictures and what other work uses. */
export function ModelSection({ form, errors, set, open, onOpen }: Props) {
    // The limits the catalogue gave for the last chosen model. A model change refills them, but a
    // number someone typed is theirs and stays: only an empty field or one we filled is replaced.
    const limitsFilled = useRef({ contextWindow: '', maxTokens: '' })
    // The language model the picture reader is following.
    const followed = useRef({ provider: form.provider, model: form.model })
    const pickModel = (choice: { provider: string; model: string; info?: ModelSummary }) => {
        const patch: Partial<AgentForm> = {
            provider: choice.provider,
            model: choice.model,
            ...refilledLimits(form, limitsFilled.current, choice.info),
        }
        limitsFilled.current = modelLimits(choice.info)
        // The picture reader follows the language model, when that can read pictures, until someone
        // gives it one of its own: only blanks and last time's choice move.
        const follows = (provider: string, model: string) =>
            (!provider || provider === followed.current.provider) && (!model || model === followed.current.model)
        if (choice.info?.caps.image_input === true && follows(form.visionProvider, form.visionModel)) {
            patch.visionProvider = choice.provider
            patch.visionModel = choice.model
        }
        followed.current = { provider: choice.provider, model: choice.model }
        set(patch)
    }

    const info = useModelInfo(form.provider, form.model)
    const [readerOther, setReaderOther] = useState(form.readImage && form.visionOwn)
    const reader = readerOther ? OTHER : OWN
    const summary = [
        form.contextWindow || form.maxTokens ? 'Own limits' : 'From the model',
        readerOther ? 'another model reads pictures' : '',
    ]
        .filter(Boolean)
        .join(', ')

    return (
        <>
            <ModelSelect compact provider={form.provider} model={form.model} forAgent={form.agentId || undefined} onChange={pickModel} />
            {(errors.provider || errors.model) && <p className="type-small text-failed-text">{errors.provider ?? errors.model}</p>}
            <div className="grid grid-cols-1 gap-14 sm:grid-cols-2">
                <EffortSelect value={form.effort} model={form.model ? info : null} unset="Model default" helper="Higher thinks longer and uses more tokens." onChange={(effort) => set({ effort })} />
            </div>
            <SettingsFold label="Limits and pictures" summary={summary} open={!!open.limits} onOpenChange={(o) => onOpen('limits', o)}>
                <div className="grid grid-cols-1 gap-14 sm:grid-cols-2">
                    <TextField
                        label="Context window"
                        mono
                        suffix="tokens"
                        inputMode="numeric"
                        value={form.contextWindow}
                        placeholder="From the model"
                        invalid={!!errors.contextWindow}
                        helper={errors.contextWindow}
                        onChange={(e) => set({ contextWindow: e.target.value })}
                    />
                    <TextField
                        label="Longest reply"
                        mono
                        suffix="tokens"
                        inputMode="numeric"
                        value={form.maxTokens}
                        placeholder="From the model"
                        invalid={!!errors.maxTokens}
                        helper={errors.maxTokens}
                        onChange={(e) => set({ maxTokens: e.target.value })}
                    />
                    <TextField
                        label="Most steps in one turn"
                        mono
                        inputMode="numeric"
                        value={form.thinkingDepth}
                        onChange={(e) => set({ thinkingDepth: e.target.value })}
                    />
                    <Select
                        label="Pictures are read by"
                        options={[
                            { value: OWN, label: 'Its own model' },
                            { value: OTHER, label: 'Another model' },
                        ]}
                        value={reader}
                        onChange={(v) => {
                            const other = v === OTHER
                            setReaderOther(other)
                            set(other ? { readImage: true, visionOwn: true } : { visionOwn: false })
                        }}
                    />
                </div>
                {readerOther && (
                    <ModelSelect
                        compact
                        needsImages
                        providerLabel="Picture reader"
                        modelLabel="Its model"
                        provider={form.visionProvider}
                        model={form.visionModel}
                        forAgent={form.agentId || undefined}
                        onChange={(c) => set({ visionProvider: c.provider, visionModel: c.model })}
                    />
                )}
                {errors.vision && <p className="type-small text-failed-text">{errors.vision}</p>}
            </SettingsFold>
            <OtherActivities form={form} errors={errors} set={set} open={open} onOpen={onOpen} />
        </>
    )
}
