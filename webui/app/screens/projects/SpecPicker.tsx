import { HighlightMatch, Icon, Picker } from '@vizier/design'
import { useMemo, useState } from 'react'
import { findSpecs, specName } from '../../lib/projects'

const Number = ({ number }: { number?: string }) => (number ? <span className="shrink-0 type-mono-sm text-faint">{number}</span> : null)

/** Which spec the panel shows, found by its number or its words. Alone, it is only named. */
export function SpecPicker({ specs, value, onChange }: { specs: string[]; value: string; onChange: (path: string) => void }) {
    const [query, setQuery] = useState('')
    const sections = useMemo(() => [{ items: findSpecs(specs, query) }], [specs, query])
    const { number, words } = specName(value)
    const name = (
        <>
            <Number number={number} />
            <span className="min-w-0 flex-1 truncate type-ui-medium text-fg">{words}</span>
        </>
    )
    if (specs.length < 2)
        return (
            <p title={value} className="flex items-baseline gap-8">
                {name}
            </p>
        )
    return (
        <Picker<string>
            label="Specs"
            width="trigger"
            itemHeight={36}
            trigger={
                <button type="button" title={value} aria-label={`Spec: ${number ? `${number} ` : ''}${words}`} className="flex h-34 w-full items-center gap-8 rounded-md border border-border well shadow-well pr-10 pl-12 text-left hover:border-border-hover">
                    {name}
                    <Icon name="chevron-down" size={14} tone="muted" />
                </button>
            }
            onOpenChange={(open) => !open && setQuery('')}
            search={{ placeholder: 'Find a spec', total: specs.length, value: query, onChange: setQuery }}
            selectedKey={value}
            sections={sections}
            getKey={(path) => path}
            renderItem={(path, { query: asked }) => {
                const found = specName(path)
                return (
                    <span className="flex min-w-0 flex-1 items-baseline gap-10" title={path}>
                        <Number number={found.number} />
                        <span className="min-w-0 flex-1 truncate type-ui text-fg">
                            <HighlightMatch text={found.words} query={asked} />
                        </span>
                        {path === value && <Icon name="check" size={14} className="self-center" />}
                    </span>
                )
            }}
            onSelect={onChange}
            empty="No spec matches."
        />
    )
}
