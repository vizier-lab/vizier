import { ContextButton, ContextFact, ContextMeter, Picker } from '@vizier/design'
import { useEffect, useRef } from 'react'
import type { ChatChoice } from '../../lib/modelOverride'
import { useMobile } from '../../lib/useMobile'
import { levelInForce, modelDisplay, modelLabel, modelList, useModelChoices, type AgentModel } from './modelChoices'

type Props = {
    value: ChatChoice | null
    /** The agent's own model and thinking effort, used until something else is chosen. */
    defaultModel?: AgentModel
    /** How full the conversation's context is; unknown for a model just chosen. */
    context?: { used: number; window: number }
    onChange: (choice: ChatChoice | null) => void
    onAvailabilityChange?: (available: boolean) => void
}

/** The context ring, which opens the choice of model and thinking effort for this conversation. */
export function ModelOverridePicker({ value, defaultModel, context, onChange, onAvailabilityChange }: Props) {
    const models = useModelChoices(value, defaultModel)
    const { choices, current, loading, failed, loaded, saved, stale, available, reset } = models
    const mobile = useMobile()
    // The list hangs from the whole message box, not from the small button in it.
    const box = useRef<HTMLElement | null>(null)

    useEffect(() => {
        onAvailabilityChange?.(available)
    }, [available, onAvailabilityChange])

    // A saved choice is named only once the catalogue has confirmed it; until then (and for an
    // unverified value) the button reads Agent default rather than naming a model it may not
    // be able to use.
    const shown = value?.model && loaded && saved ? modelDisplay(saved) : null
    const currentLabel = current ? modelDisplay(current) : null
    // The catalogue's name without its vendor ("Anthropic: …"), which the tooltip's id already says.
    const short = current?.name.replace(/^[^:]+:\s+/, '') ?? (stale ? 'Model unavailable' : 'Agent default')
    const meter = context && !mobile
    const note = failed
        ? { tone: 'text-failed-text', text: 'Couldn’t load chat models.' }
        : stale
          ? { tone: 'text-retrying', text: `${stale} is unavailable. Choose another model.` }
          : choices.length === 0 && !loading
            ? { tone: 'text-faint', text: 'No eligible chat models are available.' }
            : null
    return (
        <span ref={(el) => void (box.current = el?.closest<HTMLElement>('[data-composer-box]') ?? null)} className="inline-flex min-w-0">
            <Picker
                {...modelList(models, onChange, mobile)}
                sheetFact={context && <ContextFact used={context.used} window={context.window} />}
                // It opens on the provider in use, whatever was looked at last time.
                onOpenChange={(open) => !open && reset()}
                width={400}
                maxHeight={252}
                align="end"
                anchor={box}
                sheet={mobile ? 'Model' : undefined}
                header={
                    (meter || note) && (
                        <div className="shrink-0 border-b border-border">
                            {meter && <ContextMeter used={context.used} window={context.window} />}
                            {note && <p className={`px-14 pb-12 type-small ${meter ? '' : 'pt-12'} ${note.tone}`}>{note.text}</p>}
                        </div>
                    )
                }
                trigger={
                    <ContextButton
                        aria-label={`Chat model: ${shown ?? currentLabel ?? 'Agent default'}`}
                        model={shown ?? currentLabel ?? (defaultModel ? modelLabel(defaultModel) : 'Agent default')}
                        context={context}
                        label={short}
                        unavailable={!!stale}
                        level={levelInForce(models)}
                    />
                }
            />
        </span>
    )
}
