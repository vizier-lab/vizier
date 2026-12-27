import { Button, Dialog, EntryList, EntryRow, FilterTabs, MenuDivider, MenuItem, MoreMenu, Skeleton, TextField } from '@vizier/design'
import { useCallback, useEffect, useRef, useState } from 'react'
import { Navigate, useNavigate, useParams, useSearchParams } from 'react-router'
import { createDoc, deleteBundle, exportBundle, importBundle, listBundles, listDocs, searchMemory, type Bundle, type MemorySummary, type Passage } from '../api/endpoints/memory'
import { useAgentAllows } from '../lib/access'
import { count, relativeTime } from '../lib/format'
import { bySize } from '../lib/memoryGraph'
import { bundleHref, docHref } from '../lib/memoryTree'
import { PAGE_SIZE } from '../lib/paging'
import { BundleMap, DocumentMap } from '../screens/memory/MemoryMap'
import { MemoryDocument } from '../screens/memory/MemoryDocument'
import { ConfirmDialog } from '../screens/shared/ConfirmDialog'
import { FindBar, Group, NothingMatched, PageEmpty, PagedGroup, Pager, Section, Sections, hit, useGo, useListView } from '../screens/shared/Entries'
import { PageFrame } from '../screens/shared/PageFrame'
import { toast } from '../stores/toasts'

/** How many of a bundle's documents show when it is opened in place. */
const PEEK = 10

const slugify = (s: string) =>
    s.toLowerCase().normalize('NFKD').replace(/[^a-z0-9]+/g, '-').replace(/^-+|-+$/g, '')

const failed = (what: string) => (e: unknown) => toast.error(what, e instanceof Error ? e.message : undefined)

/**
 * Memory: who the agent is, then its bundles, as a list or a map. `/memory/:bundle` lists one
 * bundle's documents, as either too, and `/memory/:bundle/:path` is one document.
 */
export default function Memory() {
    const { agentId = '', '*': splat = '' } = useParams()
    const [params] = useSearchParams()
    const [rawBundle, ...rawPath] = splat.split('/').filter(Boolean)
    const bundle = rawBundle ? decodeURIComponent(rawBundle) : undefined
    const doc = bundle && rawPath.length ? rawPath.map(decodeURIComponent).join('/').replace(/\.md$/, '') : undefined
    // Links from before documents had their own address.
    const legacyDoc = params.get('doc')
    if (bundle && legacyDoc) return <Navigate replace to={docHref(agentId, bundle, legacyDoc)} />
    if (bundle && doc) return <MemoryDocument agentId={agentId} bundle={bundle} path={doc} />
    return <Library key={`${agentId}/${bundle ?? ''}`} agentId={agentId} bundle={bundle} />
}

/** The list of bundles, or one of them: they share what can be created, exported and deleted. */
function Library({ agentId, bundle }: { agentId: string; bundle?: string }) {
    const navigate = useNavigate()
    const [params, setParams] = useSearchParams()
    const view = useListView()
    // Reading needs only the page; anything that changes memory needs the write grant.
    const writes = useAgentAllows(agentId, 'write_memory')
    const [bundles, setBundles] = useState<Bundle[] | null>(null)
    const [error, setError] = useState<string>()
    const [creating, setCreating] = useState<'bundle' | 'memory' | null>(null)
    const [deleting, setDeleting] = useState<string | null>(null)
    const importer = useRef<HTMLInputElement>(null)
    const found = usePassages(agentId, view.all ? '' : view.q, bundle)

    const load = useCallback(async () => {
        try {
            setBundles(await listBundles(agentId))
            setError(undefined)
        } catch (e) {
            setError(e instanceof Error ? e.message : 'Memory could not be loaded.')
        }
    }, [agentId])
    useEffect(() => void load(), [load])

    const doExport = async (name: string) => {
        try {
            const url = URL.createObjectURL(await exportBundle(agentId, name))
            const a = document.createElement('a')
            a.href = url
            a.download = `${name}.zip`
            a.click()
            URL.revokeObjectURL(url)
        } catch (e) {
            failed("Couldn't export")(e)
        }
    }

    const doDelete = async () => {
        if (!deleting) return
        try {
            await deleteBundle(agentId, deleting, true)
            toast.success(`Deleted ${deleting}`)
            setDeleting(null)
            if (bundle) navigate(`/${agentId}/memory`, { replace: true })
            else void load()
        } catch (e) {
            failed("Couldn't delete the bundle")(e)
        }
    }

    const doImport = async (file: File) => {
        try {
            const r = await importBundle(agentId, file)
            toast.success(`Imported ${r.imported.length} document${r.imported.length === 1 ? '' : 's'}`, r.skipped.length ? `${r.skipped.length} skipped` : undefined)
            void load()
        } catch (e) {
            failed("Couldn't import")(e)
        }
    }

    const menu = (b: Bundle) => (
        <MoreMenu label={`More for ${b.name}`}>
            <MenuItem label="Export" onClick={() => void doExport(b.name)} />
            {/* The reserved bundle stays: its documents can only be deleted one by one. */}
            {writes && !b.protected && (
                <>
                    <MenuDivider />
                    <MenuItem label="Delete bundle" tone="danger" onClick={() => setDeleting(b.name)} />
                </>
            )}
        </MoreMenu>
    )

    const here = bundles?.find((b) => b.name === bundle)
    const core = bundles?.find((b) => b.protected)
    const rest = bySize((bundles ?? []).filter((b) => !b.protected))
    const nothing = bundles !== null && bundles.length === 0
    const every = !bundle && view.all === 'bundles'
    const map = !every && params.get('view') === 'map'
    const row = (b: Bundle) => (
        <EntryRow key={b.name} name={b.name} fact={count(b.concept_count)} action={menu(b)}>
            <NewestDocs agentId={agentId} bundle={b} className="mt-0" />
        </EntryRow>
    )

    const body = () => {
        if (error) return <PageEmpty kind="error" title="Couldn’t load memory" message={error} />
        if (!bundles) return <Skeleton variant="sections" />
        if (nothing) {
            return (
                <PageEmpty
                    kind="empty"
                    icon="memory"
                    title="Nothing remembered yet"
                    message={`Memory is the agent’s library: documents grouped into bundles. The agent writes here as it learns${writes ? ', and so can you' : ''}.`}
                    action={
                        writes && (
                            <Button variant="primary" icon="plus" onClick={() => setCreating('memory')}>
                                New memory
                            </Button>
                        )
                    }
                />
            )
        }
        if (map) return bundle ? <DocumentMap agentId={agentId} bundle={bundle} /> : <BundleMap agentId={agentId} bundles={bundles} />
        if (every) {
            return (
                <>
                    <FindBar label="Search bundles" value={view.q} onValueChange={view.setQ} />
                    <PagedGroup label="Bundles" items={rest.filter((b) => hit(view.q, b.name))} render={row} page={view.page} onPage={view.setPage} />
                </>
            )
        }
        if (bundle) {
            return <BundleDocs agentId={agentId} bundle={bundle} found={found} view={view} />
        }
        return (
            <>
                <FindBar label="Search what it remembers" value={view.q} onValueChange={view.setQ} />
                {view.q ? (
                    <Passages agentId={agentId} found={found} />
                ) : (
                    <Sections>
                        {core && (
                            <Section title="Core" description="Who the agent is.">
                                <NewestDocs agentId={agentId} bundle={core} />
                            </Section>
                        )}
                        {rest.length > 0 && (
                            <Section title="Bundles" description={rest.length > PEEK ? 'The largest first.' : undefined}>
                                <Group label="Bundles" items={rest} render={row} all={`/${agentId}/memory?all=bundles`} />
                            </Section>
                        )}
                    </Sections>
                )}
            </>
        )
    }

    return (
        <PageFrame
            title={bundle ?? (every ? 'Bundles' : 'Memory')}
            back={bundle || every ? { href: `/${agentId}/memory${map ? '?view=map' : ''}`, label: 'Memory' } : undefined}
            width="column"
            fill={map && !error && !!bundles}
            actions={
                <>
                    {!every && bundles && !nothing && (
                        <FilterTabs
                            aria-label="Show as"
                            value={map ? 'map' : 'list'}
                            onChange={(v) => setParams(v === 'map' ? { view: 'map' } : {}, { replace: true })}
                            options={[
                                { value: 'list', label: 'List' },
                                { value: 'map', label: 'Map' },
                            ]}
                        />
                    )}
                    {writes && !nothing && !every && (
                        <Button variant="primary" icon="plus" onClick={() => setCreating('memory')}>
                            New memory
                        </Button>
                    )}
                    {here && menu(here)}
                    {writes && !bundle && !every && (
                        <MoreMenu label="More for Memory">
                            <MenuItem label="New bundle" onClick={() => setCreating('bundle')} />
                            <MenuItem label="Import a bundle" onClick={() => importer.current?.click()} />
                        </MoreMenu>
                    )}
                </>
            }
        >
            <input
                ref={importer}
                type="file"
                accept=".zip"
                hidden
                onChange={(e) => {
                    const file = e.target.files?.[0]
                    // Cleared, so choosing the same file again still counts as a change.
                    e.target.value = ''
                    if (file) void doImport(file)
                }}
            />
            {body()}

            <NewMemoryDialog
                kind={creating}
                bundle={bundle}
                onClose={() => setCreating(null)}
                onCreate={async (b, title) => {
                    const isBundle = creating === 'bundle'
                    // A bundle exists once it has a document, so a new bundle starts with its index note.
                    const r = await createDoc(agentId, {
                        title: isBundle ? b : title,
                        content: isBundle ? `# ${b}\n\nWhat this bundle holds.\n` : `# ${title}\n\n`,
                        bundle: b,
                        path: isBundle ? 'index' : slugify(title),
                        tags: [],
                    })
                    setCreating(null)
                    // A new memory goes straight to its editor; a new bundle opens.
                    navigate(isBundle ? bundleHref(agentId, r.bundle) : `${docHref(agentId, r.bundle, r.path)}?edit=1`)
                }}
            />

            <ConfirmDialog
                open={deleting !== null}
                title={`Delete ${deleting ?? 'bundle'}?`}
                removes={['The bundle and every document in it', 'Their version history']}
                confirmWord={deleting ?? undefined}
                confirmLabel="Delete bundle"
                onConfirm={() => void doDelete()}
                onCancel={() => setDeleting(null)}
            />
        </PageFrame>
    )
}

const titleOf = (d: MemorySummary) => d.title || d.path.replace(/\.md$/, '').split('/').pop()!

function DocRow({ agentId, doc, path }: { agentId: string; doc: MemorySummary; path?: boolean }) {
    const go = useGo()
    return <EntryRow name={titleOf(doc)} detail={path ? doc.path.replace(/\.md$/, '') : undefined} fact={relativeTime(doc.updated_at)} {...go(docHref(agentId, doc.bundle, doc.path))} />
}

/** A bundle's newest documents, read when it is opened. The rest are on its own page. */
function NewestDocs({ agentId, bundle, className }: { agentId: string; bundle: Bundle; className?: string }) {
    const go = useGo()
    const [docs, setDocs] = useState<{ items: MemorySummary[]; total: number } | null | undefined>(undefined)
    useEffect(() => {
        let live = true
        listDocs(agentId, bundle.name, 0, PEEK).then(
            (p) => live && setDocs({ items: p.memories, total: p.total }),
            () => live && setDocs(null)
        )
        return () => {
            live = false
        }
    }, [agentId, bundle])
    if (docs === undefined) return <Skeleton variant="rows" lines={3} />
    if (docs === null) return <p className="type-small text-failed-text">Its documents could not be loaded.</p>
    return (
        <EntryList aria-label={`Documents in ${bundle.name}`} className={className} showAll={docs.total > docs.items.length ? { total: docs.total, label: 'Open all', ...go(bundleHref(agentId, bundle.name)) } : undefined}>
            {docs.items.map((d) => (
                <DocRow key={d.path} agentId={agentId} doc={d} />
            ))}
        </EntryList>
    )
}

/** Every document of one bundle, a page at a time: the newest first, or by address. */
function BundleDocs({ agentId, bundle, found, view }: { agentId: string; bundle: string; found: Found; view: ReturnType<typeof useListView> }) {
    const [params, setParams] = useSearchParams()
    const byName = params.get('sort') === 'name'
    const [docs, setDocs] = useState<{ items: MemorySummary[]; total: number } | null>(null)
    const [error, setError] = useState<string>()
    useEffect(() => {
        let live = true
        listDocs(agentId, bundle, (view.page - 1) * PAGE_SIZE, PAGE_SIZE, byName).then(
            (p) => live && (setDocs({ items: p.memories, total: p.total }), setError(undefined)),
            (e) => live && setError(e instanceof Error ? e.message : 'Try again in a moment.')
        )
        return () => {
            live = false
        }
    }, [agentId, bundle, view.page, byName])

    if (error) return <PageEmpty kind="error" title="Couldn’t load this bundle" message={error} />
    if (!docs) return <Skeleton variant="sections" />
    if (docs.total === 0) return <PageEmpty kind="empty" icon="memory" title="No documents in this bundle" message="It may have been deleted." />
    return (
        <>
            <FindBar label={`Search in ${bundle}`} value={view.q} onValueChange={view.setQ}>
                {!view.q && (
                    <FilterTabs
                        aria-label="Order"
                        value={byName ? 'name' : 'new'}
                        onChange={(v) => setParams(v === 'name' ? { sort: 'name' } : {}, { replace: true })}
                        options={[
                            { value: 'new', label: 'Newest' },
                            { value: 'name', label: 'A to Z' },
                        ]}
                    />
                )}
            </FindBar>
            {view.q ? (
                <Passages agentId={agentId} found={found} inBundle />
            ) : (
                <>
                    <EntryList aria-label="Documents" className="mt-0">
                        {docs.items.map((d) => (
                            <DocRow key={d.path} agentId={agentId} doc={d} path={byName} />
                        ))}
                    </EntryList>
                    <Pager page={view.page} total={docs.total} onPage={view.setPage} />
                </>
            )}
        </>
    )
}

/** What a search found: `undefined` while it looks, `null` when it could not. */
type Found = Passage[] | null | undefined

/** Passage search, after a pause in typing. */
function usePassages(agentId: string, query: string, bundle?: string): Found {
    const q = query.trim()
    const [found, setFound] = useState<Found>(undefined)
    useEffect(() => {
        setFound(undefined)
        if (!q) return
        let live = true
        const t = setTimeout(
            () =>
                searchMemory(agentId, q, bundle).then(
                    (r) => live && setFound(r),
                    () => live && setFound(null)
                ),
            300
        )
        return () => {
            live = false
            clearTimeout(t)
        }
    }, [agentId, q, bundle])
    return found
}

function Passages({ agentId, found, inBundle }: { agentId: string; found: Found; inBundle?: boolean }) {
    const go = useGo()
    if (found === undefined) return <Skeleton variant="rows" />
    if (found === null) return <PageEmpty kind="error" title="The search didn’t work" message="Try again in a moment." />
    if (found.length === 0) return <NothingMatched message="It searches meaning, not just words: try saying it another way." />
    return (
        <>
            <EntryList aria-label="Found" className="mt-0">
                {found.map((p, i) => (
                    <EntryRow key={`${p.bundle}/${p.path}/${i}`} name={p.title} detail={p.text} fact={inBundle ? undefined : p.bundle} {...go(docHref(agentId, p.bundle, p.path))} />
                ))}
            </EntryList>
            <p className="pt-12 type-small text-faint">The closest matches by meaning, 20 at most.{inBundle && ' To find a document by its name, use A to Z.'}</p>
        </>
    )
}

function NewMemoryDialog({ kind, bundle: initial, onClose, onCreate }: { kind: 'bundle' | 'memory' | null; bundle?: string; onClose: () => void; onCreate: (bundle: string, title: string) => Promise<void> }) {
    const [bundle, setBundle] = useState('')
    const [title, setTitle] = useState('')
    const [busy, setBusy] = useState(false)
    useEffect(() => {
        if (kind) (setBundle(kind === 'memory' ? (initial ?? '') : ''), setTitle(''))
    }, [kind, initial])

    const isBundle = kind === 'bundle'
    const b = slugify(bundle)
    const valid = b !== '' && (isBundle || slugify(title) !== '')

    const create = async () => {
        setBusy(true)
        try {
            await onCreate(b, title.trim())
        } catch (e) {
            failed("Couldn't create it")(e)
        } finally {
            setBusy(false)
        }
    }

    return (
        <Dialog open={kind !== null} title={isBundle ? 'New bundle' : 'New memory'} confirmLabel="" onConfirm={() => {}} onCancel={onClose}>
            <form
                className="flex flex-col gap-16"
                onSubmit={(e) => {
                    e.preventDefault()
                    if (valid) void create()
                }}
            >
                <TextField label="Bundle" mono value={bundle} onChange={(e) => setBundle(e.target.value)} helper={b ? `Saved as ${b}` : 'A short name for a group of documents'} autoFocus={isBundle || !initial} />
                {!isBundle && (
                    <TextField
                        label="Title"
                        value={title}
                        onChange={(e) => setTitle(e.target.value)}
                        helper={slugify(title) ? `Saved as ${b || 'bundle'}/${slugify(title)}.md. You write it next.` : 'You write the document next, in the full editor'}
                        autoFocus={!!initial}
                    />
                )}
                <div className="flex justify-end gap-8">
                    <Button type="button" onClick={onClose}>
                        Cancel
                    </Button>
                    <Button type="submit" variant="primary" loading={busy} disabled={!valid}>
                        {isBundle ? 'Create bundle' : 'Create and edit'}
                    </Button>
                </div>
            </form>
        </Dialog>
    )
}
