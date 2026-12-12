import type { AgentDraft } from '../../../lib/agentDraft'
import { modelLimits } from '../../../lib/agentForm'
import { ModelSelect } from '../ModelSelect'

type Props = { draft: AgentDraft; onDraft: (d: AgentDraft) => void; errors: Record<string, string> }

/** Guided's second page: the model, never chosen for the person. */
export function ModelPage({ draft, onDraft, errors }: Props) {
    const f = draft.form
    return (
        <div className="flex flex-col gap-8" data-invalid={!!(errors.provider || errors.model) || undefined} tabIndex={errors.provider || errors.model ? -1 : undefined}>
            <ModelSelect
                provider={f.provider}
                model={f.model}
                onChange={({ provider, model, info }) =>
                    // The dream cycle follows the language model until it is given one of its own.
                    onDraft({ ...draft, form: { ...f, provider, model, dreamProvider: provider, dreamModel: model, ...modelLimits(info) } })
                }
            />
            {(errors.provider || errors.model) && (
                <p role="alert" className="type-small text-failed-text">
                    {errors.provider ?? errors.model}
                </p>
            )}
        </div>
    )
}
