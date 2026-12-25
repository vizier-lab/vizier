import { Select } from '@vizier/design'
import type { ModelSummary } from '../../../api/endpoints/catalogue'
import { effortLabel, replacedNote, type Effort } from '../../../lib/effort'

type Props = {
    value: Effort | ''
    /** The model it is for: null when it isn't in the catalogue, undefined while that loads. */
    model: ModelSummary | null | undefined
    /** What choosing nothing means: "Model default". */
    unset: string
    helper?: string
    onChange: (effort: Effort | '') => void
}

/** How hard a model thinks, out of the levels that model has. */
export function EffortSelect({ value, model, unset, helper, onChange }: Props) {
    const offered = model?.caps.effort ?? []
    const none = model !== undefined && offered.length === 0
    const replaced = replacedNote(value || null, offered)
    // The saved level stays in the list while the model lacks it, so the field shows what was chosen.
    const listed = value && !offered.includes(value) ? [...offered, value] : offered
    return (
        <Select<string>
            label="Thinking effort"
            disabled={none}
            // A model without levels ignores a saved one, which is kept for the next model.
            value={none ? '' : value}
            options={[{ value: '', label: none ? 'Not on this model' : unset }, ...listed.map((e) => ({ value: e as string, label: effortLabel(e) }))]}
            helper={replaced ? <span className="text-retrying">{replaced}</span> : none ? undefined : helper}
            onChange={(e) => onChange(e as Effort | '')}
        />
    )
}
