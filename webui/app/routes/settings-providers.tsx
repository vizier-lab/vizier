import { Button, CollectionMark, Dialog, EntryList, EntryRow, MenuDivider, MenuItem, MoreMenu, ProviderLogo, Skeleton } from '@vizier/design'
import { useCallback, useEffect, useMemo, useState } from 'react'
import { useNavigate } from 'react-router'
import { ApiError } from '../api/client'
import { allProviders, type ProviderSummary } from '../api/endpoints/catalogue'
import { listCollections, type Collection } from '../api/endpoints/collections'
import {
    catalogueStatus,
    connectedProviders,
    customProviders,
    deleteCustom,
    deleteProvider,
    refreshCatalogue,
    type AffectedAgent,
    type CatalogueStatus,
    type ConnectedProvider,
    type CustomProvider,
} from '../api/endpoints/providers'
import { relativeTime } from '../lib/format'
import type { SsoStateView } from '../lib/providers'
import { credentialText, customCredentialText, inUseMessage, ssoStateOf, usageText } from '../lib/providers'
import { invalidateCatalogue, logoOf } from '../lib/catalogue'
import { collectionSummary, collectionUse } from '../lib/collections'
import { ConnectForm } from '../screens/providers/ConnectForm'
import { CustomProviderForm } from '../screens/providers/CustomProviderForm'
import { ModelsDrawer } from '../screens/providers/ModelsDrawer'
import { ConfirmDialog } from '../screens/shared/ConfirmDialog'
import { FindBar, NothingMatched, PageEmpty, Section, Sections, hit, needsSearch, useGo, useListView } from '../screens/shared/Entries'
import { PageFrame } from '../screens/shared/PageFrame'
import { toast } from '../stores/toasts'

type Row =
    | { kind: 'catalogue'; provider: ConnectedProvider }
    | { kind: 'custom'; provider: CustomProvider }

type Pending = { row: Row; agents: AffectedAgent[] }

export default function SettingsProviders() {
    const navigate = useNavigate()
    const go = useGo()
    const view = useListView()
    const [connected, setConnected] = useState<ConnectedProvider[]>()
    const [custom, setCustom] = useState<CustomProvider[]>([])
    const [catalogue, setCatalogue] = useState<ProviderSummary[]>([])
    const [collections, setCollections] = useState<Collection[]>([])
    const [status, setStatus] = useState<CatalogueStatus>()
    const [error, setError] = useState<string>()
    const [connecting, setConnecting] = useState<{ provider: ProviderSummary; editing: boolean; session?: SsoStateView } | null>(
        null
    )
    const [editingCustom, setEditingCustom] = useState<CustomProvider | null>(null)
    const [models, setModels] = useState<{ id: string; name: string; custom: boolean } | null>(null)
    const [pending, setPending] = useState<Pending | null>(null)
    const [refreshing, setRefreshing] = useState(false)

    const load = useCallback(async () => {
        invalidateCatalogue()
        try {
            const [c, cu, all, st, cols] = await Promise.all([connectedProviders(), customProviders(), allProviders(), catalogueStatus().catch(() => undefined), listCollections().catch(() => [])])
            setConnected(c ?? [])
            setCustom(cu ?? [])
            setCatalogue(all ?? [])
            setStatus(st)
            setCollections(cols ?? [])
        } catch (e) {
            setError(e instanceof Error ? e.message : 'Providers could not be loaded.')
        }
    }, [])
    useEffect(() => void load(), [load])

    const rows: Row[] = useMemo(
        () => [...(connected ?? []).map((provider) => ({ kind: 'catalogue' as const, provider })), ...custom.map((provider) => ({ kind: 'custom' as const, provider }))],
        [connected, custom]
    )

    const remove = async (row: Row, confirm: boolean) => {
        try {
            if (row.kind === 'custom') await deleteCustom(row.provider.id, confirm)
            else await deleteProvider(row.provider.id, confirm)
            setPending(null)
            toast.success(`${row.provider.name} removed`)
            await load()
        } catch (e) {
            if (e instanceof ApiError && e.status === 409) {
                const agents = (e.data as { agents?: AffectedAgent[] } | undefined)?.agents ?? []
                setPending({ row, agents })
                return
            }
            setPending(null)
            toast.error('Couldn’t remove the provider', e instanceof Error ? e.message : undefined)
        }
    }

    const refresh = async () => {
        setRefreshing(true)
        try {
            setStatus(await refreshCatalogue())
            setCatalogue((await allProviders()) ?? [])
            toast.success('Catalogue refreshed')
        } catch (e) {
            toast.error('Couldn’t refresh the catalogue', e instanceof Error ? e.message : undefined)
        } finally {
            setRefreshing(false)
        }
    }

    const summaryOf = (id: string) => catalogue.find((p) => p.id === id)
    const edit = (row: Row) => {
        if (row.kind === 'custom') return setEditingCustom(row.provider)
        const provider = summaryOf(row.provider.id)
        // The state comes from the row being edited, so replacing credentials shows what the
        // stored session is doing without another call.
        if (provider) setConnecting({ provider, editing: true, session: ssoStateOf(row.provider) })
    }
    const credential = (row: Row) => (row.kind === 'custom' ? customCredentialText(row.provider) : credentialText(row.provider))
    const found = rows.filter((row) => hit(view.q, row.provider.name, row.provider.id))
    const entry = (row: Row) => {
        const { id, name } = row.provider
        const fromEnv = row.kind === 'catalogue' && row.provider.source?.startsWith('env:') && !row.provider.has_api_key
        return (
            <EntryRow
                key={`${row.kind}:${id}`}
                lead={<ProviderLogo size="sm" provider={id} name={name} {...logoOf(summaryOf(id))} />}
                name={name}
                detail={credential(row)}
                fact={usageText(row.provider.used_by)}
                selected={models?.id === id}
                onSelect={() => setModels(models?.id === id ? null : { id, name, custom: row.kind === 'custom' })}
                action={
                    <MoreMenu label={`More for ${name}`} size="sm">
                        <MenuItem label={row.kind === 'custom' ? 'Edit' : 'Replace credentials'} onClick={() => edit(row)} />
                        <MenuDivider />
                        <MenuItem label={fromEnv ? 'Delete saved credentials' : 'Delete'} tone="danger" onClick={() => void remove(row, false)} />
                    </MoreMenu>
                }
            />
        )
    }
    const add = (
        <Button variant="primary" icon="plus" onClick={() => navigate('/settings/providers/add')}>
            Add provider
        </Button>
    )

    return (
        <PageFrame title="Providers" width="column" actions={rows.length > 0 && add}>
            {error ? (
                <PageEmpty kind="error" title="Couldn’t load the providers" message={error} />
            ) : !connected ? (
                <Skeleton variant="sections" />
            ) : rows.length === 0 ? (
                <PageEmpty
                    kind="empty"
                    icon="cloud"
                    title="Nothing is connected yet"
                    message="Connect a provider to give your agents a model. Ollama runs models on your own machine, no key needed."
                    action={add}
                />
            ) : (
                <>
                    {(view.q || needsSearch(rows.length)) && <FindBar label="Search providers" value={view.q} onValueChange={view.setQ} />}
                    <Sections>
                        <Section title="Connected" description="Keys are stored in Vizier; environment variables still work.">
                            {found.length > 0 ? <EntryList aria-label="Connected providers">{found.map(entry)}</EntryList> : <NothingMatched />}
                        </Section>
                        <Section title="Collections" description="Your own sets of models, picked from any connected provider.">
                            {collections.length > 0 ? (
                                <EntryList aria-label="Model collections">
                                    {collections.map((collection) => (
                                        <EntryRow
                                            key={collection.id}
                                            lead={<CollectionMark name={collection.name} />}
                                            name={collection.name}
                                            detail={collectionSummary(collection)}
                                            fact={collectionUse(collection.agents)}
                                            {...go(`/settings/collections/${encodeURIComponent(collection.id)}`)}
                                        />
                                    ))}
                                </EntryList>
                            ) : (
                                <p className="type-ui text-muted">None yet. A collection gives agents one name to use, like “Everyday”, and you decide which models stand behind it.</p>
                            )}
                            <Button icon="plus" className={collections.length > 0 ? 'mt-6 self-start' : 'self-start'} onClick={() => navigate('/settings/collections/new')}>
                                New collection
                            </Button>
                        </Section>
                        <Section title="Catalogue" description="The providers and models Vizier knows.">
                            <div className="flex flex-wrap items-center gap-12">
                                <p className="min-w-0 flex-1 type-ui text-fg">
                                    From models.dev
                                    {status && <span className="ml-8 type-small text-faint">refreshed {relativeTime(status.checked_at ?? status.fetched_at)}</span>}
                                </p>
                                <Button loading={refreshing} onClick={() => void refresh()}>
                                    Refresh
                                </Button>
                            </div>
                        </Section>
                    </Sections>
                </>
            )}

            <Dialog open={connecting !== null} title={connecting ? `${connecting.editing ? 'Replace credentials for' : 'Connect'} ${connecting.provider.name}` : ''} confirmLabel="" onConfirm={() => {}} onCancel={() => setConnecting(null)}>
                {connecting && (
                    <ConnectForm
                        key={connecting.provider.id}
                        provider={connecting.provider}
                        editing={connecting.editing}
                        session={connecting.session}
                        onCancel={() => setConnecting(null)}
                        onDone={() => {
                            setConnecting(null)
                            toast.success(`${connecting.provider.name} connected`)
                            void load()
                        }}
                    />
                )}
            </Dialog>

            <Dialog open={editingCustom !== null} title="Edit custom provider" confirmLabel="" onConfirm={() => {}} onCancel={() => setEditingCustom(null)}>
                {editingCustom !== null && (
                    <CustomProviderForm
                        key={editingCustom.id}
                        provider={editingCustom}
                        onCancel={() => setEditingCustom(null)}
                        onDone={() => {
                            setEditingCustom(null)
                            void load()
                        }}
                    />
                )}
            </Dialog>

            <ModelsDrawer provider={models} onClose={() => setModels(null)} onFetched={() => void load()} />

            <ConfirmDialog
                open={pending !== null}
                title={`Remove ${pending?.row.provider.name ?? 'provider'}?`}
                message={pending ? `These agents use it and will stop working until they get another model: ${inUseMessage(pending.agents)}.` : undefined}
                confirmLabel="Remove anyway"
                onConfirm={() => pending && void remove(pending.row, true)}
                onCancel={() => setPending(null)}
            />
        </PageFrame>
    )
}
