import { Button, EmptyState, EntryList, FilterTabs, Skeleton, integrationBrands } from '@vizier/design'
import { useMemo, useState } from 'react'
import { PERMISSIONS, useCan } from '../lib/access'
import { filterCount, findAddons, type AddonFilter } from '../lib/installIntegrations'
import { APP_FEATURE_KINDS } from '../lib/integrations'
import { LoadFailed, NoAccess, useQuestion } from '../screens/settings/integrations/InstallPage'
import { KindRow } from '../screens/settings/integrations/KindRow'
import { giveQuestion, useInstallKinds } from '../screens/settings/integrations/useInstallKinds'
import { FindBar, Section, Sections } from '../screens/shared/Entries'
import { PageFrame } from '../screens/shared/PageFrame'

const FILTERS: { value: AddonFilter; label: string }[] = [
    { value: 'all', label: 'All' },
    { value: 'used', label: 'In use' },
    { value: 'off', label: 'Off' },
]

/** The addons this install lets agents have. */
export default function SettingsAddons() {
    const allowed = useCan(PERMISSIONS.integrations)
    const { kinds, failed, reload, give, isSaving } = useInstallKinds(allowed)
    const { ask, dialog } = useQuestion()
    const [filter, setFilter] = useState<AddonFilter>('all')
    const [query, setQuery] = useState('')

    const addons = kinds?.filter((k) => k.family === 'addon' && !APP_FEATURE_KINDS.has(k.id))
    const loaded = addons !== undefined
    // Found when the filter or search changes, not when a switch does: a row that no longer
    // matches stays where it is rather than leaving from under the pointer.
    const found = useMemo(() => new Set(findAddons(addons ?? [], filter, query)), [loaded, filter, query]) // eslint-disable-line react-hooks/exhaustive-deps
    if (!allowed) return <NoAccess title="Addons" />
    const shown = addons?.filter((k) => found.has(k.id))

    return (
        <PageFrame title="Addons" width="column">
            {failed ? (
                <LoadFailed what="addons" onRetry={reload} />
            ) : (
                <>
                    <FindBar label="Search addons" value={query} onValueChange={setQuery}>
                        <FilterTabs
                            aria-label="Show"
                            value={filter}
                            onChange={setFilter}
                            options={FILTERS.map((f) => ({ ...f, count: addons ? filterCount(addons, f.value) : undefined }))}
                        />
                    </FindBar>
                    {!shown ? (
                        <Skeleton variant="sections" />
                    ) : shown.length > 0 ? (
                        <Sections>
                            {[
                                { title: 'Built in', description: 'What agents can be given, and which of them have it.', kinds: shown.filter((k) => integrationBrands[k.id]) },
                                { title: 'From plugins', description: 'What installed plugins add.', kinds: shown.filter((k) => !integrationBrands[k.id]) },
                            ]
                                .filter((group) => group.kinds.length > 0)
                                .map((group) => (
                                    <Section key={group.title} title={group.title} description={group.description}>
                                        <EntryList aria-label={group.title === 'Built in' ? 'Addons' : 'Addons from plugins'}>
                                            {group.kinds.map((kind) => (
                                                <KindRow
                                                    key={kind.id}
                                                    kind={kind}
                                                    busy={isSaving(kind.id)}
                                                    onChange={(on) => void give(kind, on ? 'available' : 'off')}
                                                    onAvailability={(value) => ask(giveQuestion(kind, value), () => void give(kind, value))}
                                                />
                                            ))}
                                        </EntryList>
                                    </Section>
                                ))}
                        </Sections>
                    ) : (
                        <NothingFound filter={filter} query={query.trim()} onSearchAll={() => setFilter('all')} />
                    )}
                </>
            )}
            {dialog}
        </PageFrame>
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
