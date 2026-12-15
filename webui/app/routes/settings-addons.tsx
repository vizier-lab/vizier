import { Button, EmptyState, FilterTabs, SearchField, Skeleton } from '@vizier/design'
import { useMemo, useState } from 'react'
import { PERMISSIONS, useCan } from '../lib/access'
import { filterCount, findAddons, type AddonFilter } from '../lib/installIntegrations'
import { LoadFailed, NoAccess, useQuestion } from '../screens/settings/integrations/InstallPage'
import { KindRow } from '../screens/settings/integrations/KindRow'
import { questionFor, useInstallKinds } from '../screens/settings/integrations/useInstallKinds'
import { SettingsFrame } from '../screens/shared/SettingsFrame'

const FILTERS: { value: AddonFilter; label: string }[] = [
    { value: 'all', label: 'All' },
    { value: 'used', label: 'In use' },
    { value: 'off', label: 'Off' },
]

/** The addons this install lets agents have. */
export default function SettingsAddons() {
    const allowed = useCan(PERMISSIONS.integrations)
    const { kinds, failed, reload, save, isSaving } = useInstallKinds(allowed)
    const { ask, dialog } = useQuestion()
    const [filter, setFilter] = useState<AddonFilter>('all')
    const [query, setQuery] = useState('')

    const addons = kinds?.filter((k) => k.family === 'addon')
    const loaded = addons !== undefined
    // Found when the filter or search changes, not when a switch does: a row that no longer
    // matches stays where it is rather than leaving from under the pointer.
    const found = useMemo(() => new Set(findAddons(addons ?? [], filter, query)), [loaded, filter, query]) // eslint-disable-line react-hooks/exhaustive-deps
    if (!allowed) return <NoAccess title="Addons" />
    const shown = addons?.filter((k) => found.has(k.id))

    return (
        <SettingsFrame
            title="Addons"
            description="Tools that come with Vizier. Any agent can be given the ones that are on. Turning one off stops it for every agent and keeps its setup."
        >
            {failed ? (
                <LoadFailed what="addons" onRetry={reload} />
            ) : (
                <div className="flex flex-col gap-16">
                    <div className="flex flex-wrap items-center justify-between gap-12">
                        <FilterTabs
                            aria-label="Show"
                            value={filter}
                            onChange={setFilter}
                            options={FILTERS.map((f) => ({ ...f, count: addons ? filterCount(addons, f.value) : undefined }))}
                        />
                        <SearchField aria-label="Search addons" placeholder="Search addons" value={query} onValueChange={setQuery} className="w-full sm:w-260" />
                    </div>
                    {!shown ? (
                        <Skeleton lines={8} />
                    ) : shown.length > 0 ? (
                        <div className="-mx-16 flex flex-col">
                            {shown.map((kind) => (
                                <KindRow key={kind.id} kind={kind} busy={isSaving(kind.id)} onChange={(on) => ask(questionFor(kind, on), () => void save(kind, on))} />
                            ))}
                        </div>
                    ) : (
                        <NothingFound filter={filter} query={query.trim()} onSearchAll={() => setFilter('all')} />
                    )}
                </div>
            )}
            {dialog}
        </SettingsFrame>
    )
}

function NothingFound({ filter, query, onSearchAll }: { filter: AddonFilter; query: string; onSearchAll: () => void }) {
    if (query && filter === 'all') return <EmptyState kind="no-results" title={`No addon matches “${query}”`} message="For anything that isn’t here, add an MCP server." />
    if (query) {
        return (
            <EmptyState
                kind="no-results"
                title={`No addon matches “${query}”`}
                message={`Only ${filter === 'off' ? 'addons that are off' : 'addons in use'} were searched.`}
                action={<Button onClick={onSearchAll}>Search all addons</Button>}
            />
        )
    }
    if (filter === 'off') return <EmptyState icon="addons" title="Every addon is on" message="Agents can be given any of them." />
    return <EmptyState icon="addons" title="No agent has an addon yet" message="Add one from an agent’s Addons page." />
}
