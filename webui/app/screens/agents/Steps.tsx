import { FilterTabs } from '@vizier/design'
import { useEffect, useRef } from 'react'

type Props<S extends string> = {
    label: string
    steps: { value: S; label: string; disabled?: boolean }[]
    step: S
    onStep: (step: S) => void
}

/**
 * The steps of a page that takes a few: pressed like tabs, with the ones that can't be opened yet
 * disabled. Going to another step starts it at its top, and says its name to a screen reader.
 */
export function Steps<S extends string>({ label, steps, step, onStep }: Props<S>) {
    const heading = useRef<HTMLHeadingElement>(null)
    const shown = useRef(step)
    useEffect(() => {
        if (shown.current === step) return
        shown.current = step
        heading.current?.focus({ preventScroll: true })
        heading.current?.parentElement?.scrollIntoView({ block: 'end' })
    }, [step])
    return (
        <div className="flex max-w-full flex-col items-start pb-0">
            <div className="max-w-full overflow-x-auto">
                <FilterTabs aria-label={label} options={steps} value={step} onChange={onStep} />
            </div>
            <h2 ref={heading} tabIndex={-1} className="sr-only">
                {steps.find((s) => s.value === step)?.label}
            </h2>
        </div>
    )
}
