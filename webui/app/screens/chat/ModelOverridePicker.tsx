import { ContextButton, ContextMeter, Picker } from '@vizier/design'
import { useEffect, useRef } from 'react'
import type { ModelOverride } from '../../api/frames'
import { useMobile } from '../../lib/useMobile'
import { modelLabel, modelList, useModelChoices } from './modelChoices'

type Props = {
    value: ModelOverride | null
    /** The agent's own model, shown when no override is chosen. */
    defaultModel?: { provider: string; model: string } | null
    /** How full the conversation's context is; unknown for a model just chosen. */
    context?: { used: number; window: number }
    onChange: (choice: ModelOverride | null) => void
    onAvailabilityChange?: (available: boolean) => void
}

/** The context ring, which opens the choice of model for this conversation. */
export function ModelOverridePicker({ value, defaultModel, context, onChange, onAvailabilityChange }: Props) {
    const models = useModelChoices(value, defaultModel)
    const { choices, loading, failed, loaded, saved, stale, available } = models
    const mobile = useMobile()
    // The list hangs from the whole message box, not from the small button in it.
    const box = useRef<HTMLElement | null>(null)

    useEffect(() => {
        onAvailabilityChange?.(available)
    }, [available, onAvailabilityChange])

    // A saved choice is named only once the catalogue has confirmed it; until then (and for an
    // unverified value) the button reads Agent default rather than naming a model it may not
    // be able to use.
    const shown = value && loaded && saved ? modelLabel(value) : null
    const note = failed
        ? { tone: 'text-failed-text', text: 'Couldn’t load chat models.' }
        : stale
          ? { tone: 'text-retrying', text: `${stale.name} is unavailable. Choose another model or Agent default.` }
          : choices.length === 0 && !loading
            ? { tone: 'text-faint', text: 'No eligible chat models are available.' }
            : null
    return (
        <span ref={(el) => void (box.current = el?.closest<HTMLElement>('[data-composer-box]') ?? null)} className="inline-flex">
            <Picker
                {...modelList(models, onChange)}
                width={320}
                align="end"
                anchor={box}
                sheet={mobile ? 'Model' : undefined}
                header={
                    (context || note) && (
                        <div className="shrink-0 border-b border-border">
                            {context && <ContextMeter used={context.used} window={context.window} />}
                            {note && <p className={`px-14 pb-12 type-small ${context ? '' : 'pt-12'} ${note.tone}`}>{note.text}</p>}
                        </div>
                    )
                }
                trigger={
                    <ContextButton
                        aria-label={`Chat model: ${shown ?? 'Agent default'}`}
                        model={shown ?? (defaultModel ? modelLabel(defaultModel) : 'Agent default')}
                        context={context}
                        unavailable={!!stale}
                    />
                }
            />
        </span>
    )
}
