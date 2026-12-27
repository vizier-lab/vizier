import { Button, EntryList, EntryRow, FileCard, FileGallery, FileTypeTag, FilterTabs, LoadMore, MenuDivider, MenuItem, MoreMenu, SearchField, Skeleton, TextField } from '@vizier/design'
import { useCallback, useEffect, useRef, useState, type ReactNode } from 'react'
import { useParams, useSearchParams } from 'react-router'
import { deleteArtifact, listArtifacts, type ArtifactItem, type ArtifactKind } from '../../api/endpoints/artifacts'
import { useAgentAllows } from '../../lib/access'
import { ARTIFACT_KINDS, artifactPath, byDate, bytesLabel } from '../../lib/artifacts'
import { downloadFile } from '../../lib/download'
import { absoluteTime, count, relativeTime } from '../../lib/format'
import { read, write } from '../../lib/remember'
import { toast } from '../../stores/toasts'
import { ConfirmDialog } from '../shared/ConfirmDialog'
import { Changes, NothingMatched, PageEmpty, Section, Sections } from '../shared/Entries'
import { FilePreviewModal, type PreviewFile } from '../shared/FilePreviewModal'
import { useFileCard } from '../shared/FileStrip'
import { PageFrame } from '../shared/PageFrame'
import { useRecordRecent } from '../search/useRecordRecent'
import { ArtifactActivity } from './ArtifactActivity'
import { ArtifactDetail } from './ArtifactDetail'

type View = 'gallery' | 'list'
const VIEW = 'vizier.artifacts.view'

// A replaced artifact keeps its id, so the version is part of the key and its picture is read again.
const keyOf = (a: ArtifactItem) => `${a.id}@${a.version}`

const toPreview = (a: ArtifactItem): PreviewFile => ({
    key: keyOf(a),
    name: a.name,
    mimeType: a.mime_type,
    size: a.size,
    url: artifactPath(a),
    gone: !a.available,
})

/** A file opened in the preview: one of the list, or one a link named that isn't loaded. */
type Opened = { key: string; alone?: ArtifactItem; details?: boolean }

export function ArtifactsGallery() {
    const { agentId = '' } = useParams()
    const manage = useAgentAllows(agentId, 'manage_artifacts')
    const [view, setView] = useState<View>(() => read<View>(VIEW, 'gallery'))
    const [search, setSearch] = useState('')
    const [q, setQ] = useState('')
    const [kind, setKind] = useState<ArtifactKind | 'all'>('all')
    const [dates, setDates] = useState(false)
    const [from, setFrom] = useState('')
    const [to, setTo] = useState('')
    const [items, setItems] = useState<ArtifactItem[]>([])
    const [next, setNext] = useState<string | null>(null)
    const [stats, setStats] = useState({ total: 0, bytes: 0 })
    const [loading, setLoading] = useState(true)
    const [more, setMore] = useState(false)
    const [error, setError] = useState<string | null>(null)
    const [opened, setOpened] = useState<Opened | null>(null)
    const [changes, setChanges] = useState(false)
    const [confirm, setConfirm] = useState<ArtifactItem | null>(null)
    const [deleting, setDeleting] = useState(false)

    // Typing narrows the list a moment after the last key, not on every one.
    useEffect(() => {
        if (search === q) return
        const t = setTimeout(() => setQ(search), 250)
        return () => clearTimeout(t)
    }, [search, q])

    const asked = useRef(0)
    const loadFirst = useCallback(async () => {
        const mine = ++asked.current
        setLoading(true)
        setError(null)
        try {
            const page = await listArtifacts(agentId, { q, kind, from, to })
            if (mine !== asked.current) return
            setItems(page.items)
            setNext(page.next ?? null)
            setStats({ total: page.total, bytes: page.total_bytes })
        } catch (e) {
            if (mine === asked.current) setError(e instanceof Error ? e.message : 'Could not load artifacts')
        } finally {
            if (mine === asked.current) setLoading(false)
        }
    }, [agentId, q, kind, from, to])

    useEffect(() => {
        void loadFirst()
    }, [loadFirst])

    const loadMore = async () => {
        if (!next || more) return
        const mine = asked.current
        setMore(true)
        try {
            const page = await listArtifacts(agentId, { q, kind, from, to, cursor: next })
            // The list was narrowed meanwhile: these belong to the one before.
            if (mine !== asked.current) return
            setItems((prev) => [...prev, ...page.items])
            setNext(page.next ?? null)
        } catch (e) {
            toast.error("Couldn't load more", e instanceof Error ? e.message : undefined)
        } finally {
            setMore(false)
        }
    }

    // An entity wiki link lands here as `?artifact=<name>`: open that file once the page has its
    // list, looking it up by name when it is not among the first (names are unique per agent).
    const [params, setParams] = useSearchParams()
    const linked = params.get('artifact')
    useEffect(() => {
        if (!linked || loading) return
        setParams(
            (prev) => {
                const rest = new URLSearchParams(prev)
                rest.delete('artifact')
                return rest
            },
            { replace: true }
        )
        const here = items.find((a) => a.name === linked)
        if (here) return setOpened({ key: keyOf(here) })
        listArtifacts(agentId, { q: linked, limit: 5 })
            .then((page) => {
                const found = page.items.find((a) => a.name === linked)
                if (found) setOpened({ key: keyOf(found), alone: found })
                else toast.error(`${linked} isn’t in Artifacts`, 'It may have been renamed or deleted.')
            })
            .catch((e) => toast.error(`Couldn’t open ${linked}`, e instanceof Error ? e.message : undefined))
    }, [linked, loading, items, agentId, setParams])

    const doDelete = async () => {
        if (!confirm) return
        setDeleting(true)
        try {
            await deleteArtifact(agentId, confirm.id)
            toast.success(`Deleted “${confirm.name}”`)
            setConfirm(null)
            setOpened(null)
            await loadFirst()
        } catch (e) {
            toast.error("Couldn't delete the artifact", e instanceof Error ? e.message : undefined)
        } finally {
            setDeleting(false)
        }
    }

    const clear = () => {
        setSearch('')
        setQ('')
        setKind('all')
        setDates(false)
        setFrom('')
        setTo('')
    }

    const narrowed = q !== '' || kind !== 'all' || from !== '' || to !== ''
    const empty = !loading && !error && items.length === 0 && !narrowed
    const shown = opened?.alone ? [opened.alone] : items
    const at = opened ? shown.findIndex((a) => keyOf(a) === opened.key) : -1
    const viewed = at >= 0 ? shown[at] : undefined
    useRecordRecent(viewed ? { href: `/${agentId}/artifacts?artifact=${encodeURIComponent(viewed.name)}`, title: viewed.name, kind: 'artifact', agentId } : null)

    const menu = (a: ArtifactItem) => (
        <MoreMenu label={`More for ${a.name}`} size="sm">
            <MenuItem icon="info" label="Details" onClick={() => setOpened({ key: keyOf(a), details: true })} />
            {a.available && <MenuItem icon="download" label="Download" onClick={() => void downloadFile(artifactPath(a), a.name)} />}
            {manage && (
                <>
                    <MenuDivider />
                    <MenuItem icon="trash" tone="danger" label="Delete…" onClick={() => setConfirm(a)} />
                </>
            )}
        </MoreMenu>
    )

    const groups = byDate(items)
    const open = (a: ArtifactItem) => setOpened({ key: keyOf(a) })

    return (
        <PageFrame
            title="Artifacts"
            width={view === 'gallery' ? 'gallery' : 'column'}
            actions={
                <>
                    {!empty && (
                        <FilterTabs
                            aria-label="Show as"
                            value={view}
                            onChange={(v) => (setView(v), write(VIEW, v))}
                            options={[
                                { value: 'gallery', label: 'Gallery' },
                                { value: 'list', label: 'List' },
                            ]}
                        />
                    )}
                    <MoreMenu label="More for Artifacts">
                        <MenuItem icon="history" label="Recent changes" onClick={() => setChanges(true)} />
                    </MoreMenu>
                </>
            }
        >
            {!empty && (
                <div className="flex flex-col gap-10 pb-12">
                    <div className="flex items-center gap-8">
                        <SearchField aria-label="Search by name" placeholder="Search by name" className="min-w-0 flex-1" value={search} onValueChange={setSearch} />
                        <MoreMenu icon="sliders" label="Filter by kind or date" selected={kind !== 'all' || dates}>
                            {ARTIFACT_KINDS.map((k) => (
                                <MenuItem key={k.value} role="menuitemradio" label={k.value === 'all' ? 'Every kind' : k.label} selected={kind === k.value} onClick={() => setKind(k.value)} />
                            ))}
                            <MenuDivider />
                            <MenuItem
                                role="menuitemcheckbox"
                                label="Between two dates"
                                selected={dates}
                                onClick={() => {
                                    if (dates) (setFrom(''), setTo(''))
                                    setDates(!dates)
                                }}
                            />
                        </MoreMenu>
                    </div>
                    {dates && (
                        <div className="flex flex-wrap items-center gap-8">
                            <div className="w-160"><TextField aria-label="Changed from" type="date" value={from} onChange={(e) => setFrom(e.target.value)} /></div>
                            <span className="type-small text-faint">to</span>
                            <div className="w-160"><TextField aria-label="Changed until" type="date" value={to} onChange={(e) => setTo(e.target.value)} /></div>
                        </div>
                    )}
                </div>
            )}

            {error ? (
                <PageEmpty kind="error" title="Couldn’t load artifacts" message={error} action={<Button onClick={() => void loadFirst()}>Retry</Button>} />
            ) : empty ? (
                <PageEmpty kind="empty" icon="folder" title="No artifacts yet" message="Promote a file from a conversation to keep it." />
            ) : loading && items.length === 0 ? (
                <Skeleton variant="sections" />
            ) : items.length === 0 ? (
                <NothingMatched message={<button type="button" className="underline underline-offset-2 hover:text-fg" onClick={clear}>Show every file</button>} />
            ) : (
                <div aria-busy={loading} className="flex flex-col">
                    {view === 'gallery' ? (
                        <div className="flex flex-col gap-20">
                            {groups.map((g) => (
                                <FileGallery key={g.title} title={g.title}>
                                    {g.items.map((a) => (
                                        <Card key={keyOf(a)} artifact={a} menu={menu(a)} onOpen={() => open(a)} />
                                    ))}
                                </FileGallery>
                            ))}
                        </div>
                    ) : (
                        <Sections>
                            {groups.map((g) => (
                                <Section key={g.title} title={g.title} sticky>
                                    <EntryList aria-label={g.title}>
                                        {g.items.map((a) => (
                                            <EntryRow
                                                key={keyOf(a)}
                                                lead={<FileTypeTag file={a.name} />}
                                                name={a.name}
                                                mono
                                                fact={a.available ? <When at={a.updated_at} /> : 'File is missing'}
                                                tone={a.available ? undefined : 'failed'}
                                                onSelect={() => open(a)}
                                                action={menu(a)}
                                            />
                                        ))}
                                    </EntryList>
                                </Section>
                            ))}
                        </Sections>
                    )}
                    <footer className="flex flex-col items-center pt-24">
                        {next && <LoadMore label="Load older" loading={more} onLoad={() => void loadMore()} />}
                        <p className="type-small text-faint">
                            {next ? `${count(items.length)} of ${count(stats.total)} files` : stats.total === 1 ? '1 file' : `${count(stats.total)} files`}
                            {!narrowed && `, ${bytesLabel(stats.bytes)} in all`}
                        </p>
                    </footer>
                </div>
            )}

            {opened && at >= 0 && (
                <FilePreviewModal
                    files={shown.map(toPreview)}
                    total={opened.alone ? undefined : stats.total}
                    index={at}
                    onIndex={(i) => setOpened({ ...opened, key: keyOf(shown[i]) })}
                    onClose={() => setOpened(null)}
                    defaultDetailsOpen={opened.details}
                    details={(i) => <ArtifactDetail key={keyOf(shown[i])} artifact={shown[i]} onDelete={manage ? () => setConfirm(shown[i]) : undefined} />}
                />
            )}
            <Changes open={changes} title="Recent changes" onClose={() => setChanges(false)}>
                <ArtifactActivity agentId={agentId} />
            </Changes>
            <ConfirmDialog
                open={confirm !== null}
                title={`Delete “${confirm?.name ?? ''}”?`}
                message="The file is removed for good. Messages that carry it will say it is unavailable, and memories lose their link to it."
                confirmLabel="Delete"
                busy={deleting}
                onConfirm={() => void doDelete()}
                onCancel={() => setConfirm(null)}
            />
        </PageFrame>
    )
}

const When = ({ at }: { at: string }) => (
    <time dateTime={at} title={absoluteTime(at)}>
        {relativeTime(at)}
    </time>
)

/** A gallery card. It reads its picture or first lines only once it comes near the screen. */
function Card({ artifact, menu, onOpen }: { artifact: ArtifactItem; menu: ReactNode; onOpen: () => void }) {
    const { ref, preview, loading } = useFileCard({
        key: keyOf(artifact),
        name: artifact.name,
        size: artifact.size,
        mimeType: artifact.mime_type,
        path: artifactPath(artifact),
        failed: !artifact.available,
    })
    return (
        <div ref={ref} className="flex min-w-0 *:flex-1">
            <FileCard
                look="gallery"
                action="open"
                name={artifact.name}
                meta={relativeTime(artifact.updated_at)}
                preview={preview}
                loading={loading}
                failed={!artifact.available}
                failedLabel="File is missing"
                menu={menu}
                onOpen={onOpen}
            />
        </div>
    )
}
