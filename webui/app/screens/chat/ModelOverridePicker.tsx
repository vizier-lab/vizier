import { Icon, Picker, ProviderLogo } from '@vizier/design'
import { useEffect, useMemo } from 'react'
import { logoOf } from '../../lib/catalogue'
import type { ModelOverride } from '../../api/frames'
import { modelLabel, modelList, useModelChoices } from './modelChoices'

type Props = {
    value: ModelOverride | null
    /** The agent's own model, shown when no override is chosen. */
    defaultModel?: { provider: string; model: string } | null
    onChange: (choice: ModelOverride | null) => void
    onAvailabilityChange?: (available: boolean) => void
}

// Sized to its text, up to 240px, so a short model name leaves no empty button beside it.
const triggerClass = 'flex h-24 w-fit min-w-0 max-w-[240px] items-center justify-end gap-6 rounded-md border border-transparent bg-transparent pr-6 pl-8 text-right type-mono-xs text-muted hover:bg-raised hover:text-fg focus-visible:border-live focus-visible:outline-none'

/** One searchable provider/model choice. The provider and complete model id remain separate. */
export function ModelOverridePicker({ value, defaultModel, onChange, onAvailabilityChange }: Props) {
    const models = useModelChoices(value, defaultModel)
    const { choices, loading, failed, loaded, saved, stale, shownProvider, available } = models
    const notifyAvailability = useMemo(() => onAvailabilityChange, [onAvailabilityChange])

    useEffect(() => {
        notifyAvailability?.(available)
    }, [available, notifyAvailability])

    // A saved choice is named only once the catalogue has confirmed it; until then (and for an
    // unverified value) the selector reads Agent default rather than naming a model it may not
    // be able to use.
    const agentModel = defaultModel ? modelLabel(defaultModel) : null
    const shown = value && loaded && saved ? modelLabel(value) : null
    const triggerText = shown ?? agentModel ?? 'Agent default'
    return (
        <div className="ml-auto flex min-w-0 max-w-full shrink flex-col items-end gap-4 [&>div]:min-w-0 [&>div]:max-w-full">
            <Picker
                {...modelList(models, onChange)}
                width={480}
                align="end"
                trigger={
                    <button type="button" aria-label={`Chat model: ${shown ?? 'Agent default'}`} className={triggerClass}>
                        {shownProvider && <ProviderLogo provider={shownProvider.id} name={shownProvider.name} size="sm" {...logoOf(shownProvider)} />}
                        <span className="min-w-0 truncate">
                            {triggerText}
                        </span>
                        {stale && <span className="shrink-0 type-small text-retrying">unavailable</span>}
                        <Icon name="chevron-down" size={12} tone="faint" />
                    </button>
                }
            />
            {failed ? <span className="type-small text-failed-text">Couldn’t load chat models.</span>
                : choices.length === 0 && !loading ? <span className="type-small text-faint">No eligible chat models are available.</span>
                    : null}
            {stale && (
                <span className="type-small text-retrying">This saved model is unavailable. Choose another model or Agent default.</span>
            )}
        </div>
    )
}
