import { Button, EntryList, EntryRow, FilterTabs, ProviderLogo, SearchField } from '@vizier/design'
import { useState } from 'react'
import type { ProviderSummary } from '../../api/endpoints/catalogue'
import { logoOf } from '../../lib/catalogue'
import { count } from '../../lib/format'
import { PageEmpty, Section, Sections } from '../shared/Entries'
import { FILTERS, sub, useProviderSearch } from './AddProvider'
import { ConnectForm } from './ConnectForm'

type Props = {
    /** Providers not connected yet. */
    providers: ProviderSummary[]
    onConnected: (provider: ProviderSummary) => void
    /** Open the custom provider form, with the name that was searched for. */
    onCustom: (name: string) => void
}

/** Settings › Add a provider: the whole catalogue, each row opening its credentials form in place. */
export function ProviderCatalogue({ providers, onConnected, onCustom }: Props) {
    const { query, setQuery, filter, setFilter, q, shown } = useProviderSearch(providers)
    const [open, setOpen] = useState<string | null>(null)
    const name = query.trim()
    const row = (p: ProviderSummary) => (
        <EntryRow
            key={p.id}
            lead={<ProviderLogo size="sm" provider={p.id} name={p.name} {...logoOf(p)} />}
            name={p.name}
            fact={sub(p) || undefined}
            open={open === p.id}
            onOpenChange={(shown) => setOpen(shown ? p.id : null)}
        >
            <ConnectForm
                provider={p}
                onCancel={() => setOpen(null)}
                onDone={() => {
                    setOpen(null)
                    onConnected(p)
                }}
            />
        </EntryRow>
    )
    const groups = [
        { title: 'Popular', items: shown.filter((p) => p.popular) },
        { title: 'A to Z', items: shown.filter((p) => !p.popular) },
    ].filter((g) => g.items.length > 0)

    return (
        <>
            <div className="flex flex-wrap items-center gap-8 pb-16">
                <SearchField aria-label="Search providers" placeholder={`Search ${count(providers.length)} providers`} className="min-w-220 flex-1" value={query} onValueChange={setQuery} />
                <FilterTabs aria-label="Kind of provider" value={filter} onChange={setFilter} options={FILTERS} />
            </div>
            {groups.length > 0 ? (
                <Sections>
                    {groups.map((g) => (
                        <Section key={g.title} title={g.title} sticky>
                            <EntryList aria-label={g.title}>{g.items.map(row)}</EntryList>
                        </Section>
                    ))}
                </Sections>
            ) : (
                <PageEmpty
                    kind="no-results"
                    title={q ? `No provider matches “${name}”` : 'Nothing in this kind'}
                    message="An endpoint that speaks the OpenAI or Anthropic protocol can be added by hand."
                    action={
                        q && (
                            <Button icon="plus" onClick={() => onCustom(name)}>
                                Create custom provider “{name}”
                            </Button>
                        )
                    }
                />
            )}
        </>
    )
}
