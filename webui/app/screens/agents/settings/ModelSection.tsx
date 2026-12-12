import { Select, SettingsFold, TextField } from '@vizier/design'
import { useRef, useState } from 'react'
import type { ModelSummary } from '../../../api/endpoints/catalogue'
import { modelLimits, refilledLimits, type AgentForm } from '../../../lib/agentForm'
import { ModelSelect } from '../ModelSelect'

type Props = {
    form: AgentForm
    errors: Record<string, string>
    set: (patch: Partial<AgentForm>) => void
    limitsOpen: boolean
    onLimitsOpen: (open: boolean) => void
}

const OWN = 'own'
const OTHER = 'other'

/** The language model, and folded under it its limits and who reads pictures. */
export function ModelSection({ form, errors, set, limitsOpen, onLimitsOpen }: Props) {
    // The limits the catalogue gave for the last chosen model. A model change refills them, but a
    // number someone typed is theirs and stays: only an empty field or one we filled is replaced.
    const limitsFilled = useRef({ contextWindow: '', maxTokens: '' })
    // The language model the dream cycle and the picture reader are following.
    const followed = useRef({ provider: form.provider, model: form.model })
    const pickModel = (choice: { provider: string; model: string; info?: ModelSummary }) => {
        const patch: Partial<AgentForm> = {
            provider: choice.provider,
            model: choice.model,
            ...refilledLimits(form, limitsFilled.current, choice.info),
        }
        limitsFilled.current = modelLimits(choice.info)
        // The dream cycle and, when it can read pictures, the picture reader follow the language
        // model until someone gives them one of their own: only blanks and last time's choice move.
        const follows = (provider: string, model: string) =>
            (!provider || provider === followed.current.provider) && (!model || model === followed.current.model)
        if (follows(form.dreamProvider, form.dreamModel)) {
            patch.dreamProvider = choice.provider
            patch.dreamModel = choice.model
        }
        if (choice.info?.caps.image_input === true && follows(form.visionProvider, form.visionModel)) {
            patch.visionProvider = choice.provider
            patch.visionModel = choice.model
        }
        followed.current = { provider: choice.provider, model: choice.model }
        set(patch)
    }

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
            <ModelSelect compact provider={form.provider} model={form.model} onChange={pickModel} />
            {(errors.provider || errors.model) && <p className="type-small text-failed-text">{errors.provider ?? errors.model}</p>}
            <SettingsFold label="Limits and pictures" summary={summary} open={limitsOpen} onOpenChange={onLimitsOpen}>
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
                        onChange={(c) => set({ visionProvider: c.provider, visionModel: c.model })}
                    />
                )}
                {errors.vision && <p className="type-small text-failed-text">{errors.vision}</p>}
            </SettingsFold>
        </>
    )
}
