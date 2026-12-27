import { Button, DiffView, Dialog, EntryList, EntryRow, FilterTabs, KeyValueList, LoadMore, MarkdownEditor, Notice, SettingsFold, Skeleton, UnsavedIndicator, type DocLink } from '@vizier/design'
import { useCallback, useEffect, useMemo, useRef, useState } from 'react'
import { useNavigate, useSearchParams } from 'react-router'
import { ApiError } from '../../api/client'
import {
    bundleGraph,
    deleteDoc,
    getDoc,
    memoryDiff,
    memoryHistory,
    memoryRevision,
    rollbackDoc,
    saveDoc,
    type GraphDto,
    type MemoryDoc,
    type MemoryRevisionSummary,
} from '../../api/endpoints/memory'
import { absoluteTime, relativeTime } from '../../lib/format'
import { collectEntityLinks, EntityBroken, rewriteEntityLinks } from '../../lib/entityLinks'
import { journalLink } from '../../lib/learning'
import { linkWikiLinks, relationLink } from '../../lib/memoryLinks'
import { bundleHref, bundleMapHref, chatFrom, docFrom, docHref, mapFrom } from '../../lib/memoryTree'
import { authorLabel, diffLines, type RevisionDiff } from '../../lib/revisions'
import { useMobile } from '../../lib/useMobile'
import { useLinkTargets } from '../../stores/linkTargets'
import { ConfirmDialog } from '../shared/ConfirmDialog'
import { DeleteSection, PageEmpty, Section, Sections, useGo } from '../shared/Entries'
import { Markdown } from '../shared/Markdown'
import { PageFrame } from '../shared/PageFrame'
import { useAction } from '../../stores/actions'
import { useAgents } from '../../stores/agents'
import { clearDraft, pendingDraft, saveDraft } from '../../stores/drafts'
import { useKeys } from '../../stores/shortcuts'
import { toast } from '../../stores/toasts'
import { useRecordRecent } from '../search/useRecordRecent'
import { useAgentAllows } from '../../lib/access'

/**
 * One memory document: its text, then what it links, its history and its details. `?edit=1` turns
 * it into its editor, `?rev=N` shows a past revision.
 */
export function MemoryDocument({ agentId, bundle, path }: DocProps) {
    const [params] = useSearchParams()
    const key = `${agentId}/${bundle}/${path}`
    const writes = useAgentAllows(agentId, 'write_memory')
    return writes && params.get('edit') ? <EditDoc key={key} agentId={agentId} bundle={bundle} path={path} /> : <ReadDoc key={key} agentId={agentId} bundle={bundle} path={path} />
}

type DocProps = { agentId: string; bundle: string; path: string }

/** One shared empty set: a context value that is a fresh object re-renders on every call. */
const NO_BROKEN: ReadonlySet<string> = new Set()

function ReadDoc({ agentId, bundle, path }: DocProps) {
    const navigate = useNavigate()
    const go = useGo()
    const [params, setParams] = useSearchParams()
    const agentName = useAgents((s) => s.agents.find((a) => a.agent_id === agentId)?.name)
    const writes = useAgentAllows(agentId, 'write_memory')
    const [doc, setDoc] = useState<MemoryDoc | null>(null)
    const [missing, setMissing] = useState(false)
    const [graph, setGraph] = useState<GraphDto | null>(null)
    const [history, setHistory] = useState<MemoryRevisionSummary[]>([])
    const [total, setTotal] = useState(0)
    const [deleting, setDeleting] = useState(false)
    useRecordRecent(doc ? { href: docHref(agentId, bundle, path), title: doc.title || path, kind: 'memory', agentId } : null)
    const [restoring, setRestoring] = useState<number | null>(null)
    const draft = useMemo(() => (doc ? pendingDraft(`memory:${agentId}:${bundle}/${path}`, doc.content) : null), [doc, agentId, bundle, path])

    const loadHistory = useCallback(
        async (offset: number) => {
            const page = await memoryHistory(agentId, bundle, path, offset)
            setTotal(page.total)
            setHistory((h) => (offset === 0 ? page.revisions : [...h, ...page.revisions]))
        },
        [agentId, bundle, path]
    )

    const load = useCallback(async () => {
        try {
            setDoc(await getDoc(agentId, bundle, path))
        } catch (e) {
            if (e instanceof ApiError && e.status === 404) setMissing(true)
            else toast.error("Couldn't load the document", e instanceof Error ? e.message : undefined)
        }
        await loadHistory(0).catch(() => {})
    }, [agentId, bundle, path, loadHistory])

    useEffect(() => void load(), [load])
    useEffect(() => {
        bundleGraph(agentId, bundle).then(setGraph, () => setGraph(null))
    }, [agentId, bundle])

    const current = history[0]
    const asked = Number(params.get('rev')) || null
    const rev = asked !== null && asked !== current?.seq ? asked : null
    const view = params.get('view') === 'changes' ? 'changes' : 'text'
    const shown = rev ?? current?.seq ?? null
    const [diff, setDiff] = useState<RevisionDiff | null>(null)
    const [old, setOld] = useState<{ seq: number; content: string } | null>(null)

    useEffect(() => {
        setDiff(null)
        if (shown === null) return
        let live = true
        const previous = history.find((r) => r.seq < shown)?.seq
        if (rev !== null && view === 'text')
            memoryRevision(agentId, bundle, path, rev).then(
                // A snapshot carries its frontmatter; the page shows the body, as it does the current text.
                (r) => live && setOld({ seq: rev, content: (r.content ?? '').replace(/^---\n[\s\S]*?\n---\n?/, '') }),
                () => live && setOld(null)
            )
        if (view === 'changes') memoryDiff(agentId, bundle, path, shown, previous).then((d) => live && setDiff(d), () => live && setDiff(null))
        return () => {
            live = false
        }
    }, [agentId, bundle, path, rev, shown, view, history])

    const top = useRef<HTMLDivElement>(null)
    const choose = (seq: number | null, nextView = view) => {
        setParams(
            (p) => {
                const n = new URLSearchParams(p)
                if (seq === null || seq === current?.seq) n.delete('rev')
                else n.set('rev', String(seq))
                if (nextView === 'changes') n.set('view', 'changes')
                else n.delete('view')
                return n
            },
            { replace: true }
        )
        top.current?.scrollIntoView({ block: 'end', behavior: 'smooth' })
    }

    const linkedFrom = useMemo<DocLink[]>(() => {
        if (!graph) return []
        const here = graph.nodes.find((n) => n.slug === path && n.bundle === bundle && !n.boundary)
        if (!here) return []
        return graph.edges
            .filter((e) => e.target === here.slug && !e.broken)
            .map((e) => graph.nodes.find((n) => n.slug === e.source))
            .filter((n): n is NonNullable<typeof n> => !!n && !n.boundary)
            .map((n) => ({ label: n.title, href: docHref(agentId, n.bundle, n.slug) }))
    }, [graph, path, bundle, agentId])

    const restore = async (seq: number) => {
        try {
            await rollbackDoc(agentId, bundle, path, seq)
            toast.success(`Restored rev ${seq}`)
            setRestoring(null)
            choose(null)
            await load()
        } catch (e) {
            toast.error("Couldn't restore", e instanceof Error ? e.message : undefined)
        }
    }

    const remove = async () => {
        try {
            await deleteDoc(agentId, bundle, path)
            toast.success(`Deleted ${doc?.title ?? path}`)
            navigate(bundleHref(agentId, bundle))
        } catch (e) {
            setDeleting(false)
            toast.error("Couldn't delete the document", e instanceof Error ? e.message : undefined)
        }
    }

    const chat = chatFrom(agentId, params.get('from'))
    const from = chat ?? mapFrom(agentId, bundle, params.get('from'))
    const back = { href: from ?? bundleHref(agentId, bundle), label: chat ? 'the conversation' : bundle }
    const at = history.find((r) => r.seq === shown)
    const seesLearning = useAgentAllows(agentId, 'edit_config')
    const why = seesLearning && at ? journalLink(agentId, { entry: at.learning_entry_id, cycle: at.dream_cycle_id }) : undefined
    const text = rev !== null ? (old?.seq === rev ? old.content : null) : (doc?.content ?? null)

    // Entity wiki links in the document: settled against the agent's index the
    // same way the conversation settles its own, so both surfaces read the same reference.
    const linkTargetsLoaded = useLinkTargets((s) => s.loaded[agentId])
    const refreshLinkTargets = useLinkTargets((s) => s.refresh)
    const resolveLinks = useLinkTargets((s) => s.resolve)
    const docLinks = useMemo(() => (text ? collectEntityLinks(text) : []), [text])
    const [brokenLinks, setBrokenLinks] = useState<ReadonlySet<string>>(NO_BROKEN)
    useEffect(() => {
        if (!linkTargetsLoaded) {
            void refreshLinkTargets(agentId)
            return
        }
        if (docLinks.length === 0) {
            setBrokenLinks(NO_BROKEN)
            return
        }
        let alive = true
        void resolveLinks(agentId, docLinks).then((map) => {
            if (!alive) return
            const next = new Set(Object.entries(map).filter(([, ok]) => !ok).map(([key]) => key))
            setBrokenLinks(next.size > 0 ? next : NO_BROKEN)
        })
        return () => {
            alive = false
        }
    }, [agentId, linkTargetsLoaded, docLinks, refreshLinkTargets, resolveLinks])
    const edit = () => navigate(`${docHref(agentId, bundle, path)}?edit=1${from ? `&from=${encodeURIComponent(from)}` : ''}`)

    if (missing) {
        return (
            <PageFrame title={path} back={back} width="column">
                <PageEmpty kind="error" title="This document isn’t there" message={`It may have been moved or deleted. ${chat ? 'The conversation' : 'Its bundle'} is one step back.`} />
            </PageFrame>
        )
    }

    const linksTo = (doc?.relations ?? []).map((r) => relationLink(agentId, bundle, r))
    const link = (l: DocLink, fact: string) => <EntryRow key={`${fact} ${l.href}`} name={l.label} detail={l.note} fact={fact} {...go(l.href)} />
    return (
        <PageFrame
            width="column"
            back={back}
            title={doc?.title ?? path}
            actions={
                writes && (
                    <Button icon="pencil" disabled={!doc} onClick={edit}>
                        Edit
                    </Button>
                )
            }
        >
            <div ref={top} />
            {writes && draft && (
                <Notice
                    className="mb-24"
                    tone="info"
                    title={`Unsaved edit from ${absoluteTime(draft.at)}`}
                    actions={
                        <Button size="sm" variant="secondary" onClick={edit}>
                            Continue editing
                        </Button>
                    }
                >
                    {draft.stale ? 'The document has changed since you started it.' : 'It is kept in this browser until you save or discard it.'}
                </Notice>
            )}
            {(rev !== null || view === 'changes') && (
                <div className="mb-24 flex flex-wrap items-center gap-12 border-b border-border pb-16">
                    <span className="flex min-w-0 flex-1 basis-200 flex-col gap-2">
                        <span className="type-ui-strong text-fg">{rev !== null ? `Revision ${rev}` : 'Current version'}</span>
                        {at && (
                            <span className="type-small text-faint">
                                {authorLabel(at.actor, at.trigger, agentName)}, {absoluteTime(at.created_at)}
                            </span>
                        )}
                    </span>
                    <FilterTabs
                        aria-label="Show"
                        value={view}
                        onChange={(v) => choose(shown, v)}
                        options={[
                            { value: 'text', label: 'Text' },
                            { value: 'changes', label: 'Changes' },
                        ]}
                    />
                    {why && (
                        <Button variant="ghost" icon="notebook-pen" onClick={go(why.href).onSelect}>
                            {why.label}
                        </Button>
                    )}
                    <Button variant="ghost" onClick={() => choose(null, 'text')}>
                        Close
                    </Button>
                    {rev !== null && writes && !at?.deleted && (
                        <Button variant="primary" onClick={() => setRestoring(rev)}>
                            Restore
                        </Button>
                    )}
                </div>
            )}
            {view === 'changes' ? (
                diff ? (
                    <DiffView variant="code" title={`rev ${diff.from_seq} → ${diff.to_seq}`} lines={diffLines(diff)} />
                ) : (
                    <Skeleton variant="lines" lines={8} />
                )
            ) : text === null ? (
                <Skeleton variant="prose" />
            ) : (
                <article className="max-w-[72ch]">
                    <EntityBroken.Provider value={brokenLinks}>
                        <Markdown size="document">{rewriteEntityLinks(agentId, linkWikiLinks(agentId, bundle, text))}</Markdown>
                    </EntityBroken.Provider>
                </article>
            )}
            {doc && (
                <div className="mt-32">
                    <Sections>
                        {linksTo.length + linkedFrom.length > 0 && (
                            <Section title="Links">
                                <EntryList aria-label="Links">
                                    {linksTo.map((l) => link(l, 'Links to'))}
                                    {linkedFrom.map((l) => link(l, 'Links here'))}
                                </EntryList>
                            </Section>
                        )}
                        {history.length > 0 && (
                            <Section title="History" description={writes ? 'Pick one to compare or restore.' : 'Pick one to compare.'}>
                                <EntryList aria-label="History">
                                    {history.map((r, i) => (
                                        <EntryRow
                                            key={r.seq}
                                            name={authorLabel(r.actor, r.trigger, agentName)}
                                            detail={`Revision ${r.seq}${r.deleted ? ', deleted' : i === 0 ? ', current' : ''}`}
                                            fact={relativeTime(r.created_at)}
                                            selected={(rev !== null || view === 'changes') && shown === r.seq}
                                            onSelect={() => choose(r.seq, 'changes')}
                                        />
                                    ))}
                                </EntryList>
                                {history.length < total && <LoadMore label="Show older" remaining={total - history.length} onLoad={() => void loadHistory(history.length)} className="justify-start! pb-0!" />}
                            </Section>
                        )}
                        <Section title="Details">
                            <SettingsFold label={doc.tags.length > 0 ? 'Tags, dates and path' : 'Dates and path'} className="-my-8">
                                <KeyValueList
                                    items={[
                                        ...(doc.tags.length > 0 ? [{ label: 'Tags', value: doc.tags.join(', ') }] : []),
                                        { label: 'Created', value: absoluteTime(doc.created_at, true) },
                                        { label: 'Updated', value: absoluteTime(doc.updated_at, true) },
                                        { label: 'Path', value: <span className="type-mono-sm">{`${bundle}/${path}.md`}</span> },
                                    ]}
                                />
                            </SettingsFold>
                        </Section>
                        {writes && <DeleteSection what="Links to it from other documents stop working." onClick={() => setDeleting(true)}>Delete document</DeleteSection>}
                    </Sections>
                </div>
            )}

            <ConfirmDialog
                open={restoring !== null}
                title={`Restore rev ${restoring}?`}
                message="The document becomes that revision's text as a new revision."
                confirmLabel="Restore"
                onConfirm={() => restoring !== null && void restore(restoring)}
                onCancel={() => setRestoring(null)}
            />
            <ConfirmDialog
                open={deleting}
                title={`Delete ${doc?.title ?? path}?`}
                removes={['The document', 'Links to it from other documents stop resolving']}
                confirmLabel="Delete document"
                onConfirm={() => void remove()}
                onCancel={() => setDeleting(false)}
            />
        </PageFrame>
    )
}

function EditDoc({ agentId, bundle, path }: DocProps) {
    const navigate = useNavigate()
    const mobile = useMobile()
    const key = `memory:${agentId}:${bundle}/${path}`
    const [params] = useSearchParams()
    const from = chatFrom(agentId, params.get('from')) ?? mapFrom(agentId, bundle, params.get('from'))
    const back = from ? docFrom(agentId, bundle, path, from) : docHref(agentId, bundle, path)
    const [doc, setDoc] = useState<MemoryDoc | null>(null)
    const [text, setText] = useState('')
    const [saving, setSaving] = useState(false)
    const [stale, setStale] = useState<ReturnType<typeof pendingDraft>>(null)
    // The revision this edit started from. Sent with the save so a concurrent edit is refused
    // rather than silently overwritten.
    const [baseSeq, setBaseSeq] = useState<number | undefined>(undefined)
    const [conflict, setConflict] = useState<{ content: string; seq: number } | null>(null)

    useEffect(() => {
        Promise.all([getDoc(agentId, bundle, path), memoryHistory(agentId, bundle, path, 0, 1).catch(() => null)])
            .then(([d, history]) => {
                setDoc(d)
                setBaseSeq(history?.revisions[0]?.seq)
                const pending = pendingDraft(key, d.content)
                setText(pending?.text ?? d.content)
                if (pending?.stale) setStale(pending)
            })
            .catch((e) => toast.error("Couldn't load the document", e.message))
    }, [agentId, bundle, path, key])

    const dirty = doc !== null && text !== doc.content
    const edit = (v: string) => {
        setText(v)
        if (doc) saveDraft(key, v, doc.content)
    }

    const save = async (over?: number) => {
        if (!doc || !dirty || saving) return
        setSaving(true)
        try {
            await saveDoc(agentId, bundle, path, { title: doc.title, content: text, tags: doc.tags, base_seq: over ?? baseSeq })
            clearDraft(key)
            toast.success('Saved')
            navigate(back)
        } catch (e) {
            // The document moved on under us. Show the newer text and let the person choose,
            // rather than overwriting it — the behaviour the removed Core page carried.
            if (e instanceof ApiError && e.status === 409) {
                const data = e.data as { latest_seq: number; content: string }
                setConflict({ content: data.content, seq: data.latest_seq })
            } else toast.error("Couldn't save", e instanceof ApiError || e instanceof Error ? e.message : undefined)
        } finally {
            setSaving(false)
        }
    }
    useAction('save', { run: () => void save() })
    const saveKeys = useKeys('save')

    return (
        <PageFrame
            fill
            back={{ href: back, label: doc?.title ?? path }}
            title={`Edit ${doc?.title ?? path}`}
            actions={
                <>
                    {dirty && <UnsavedIndicator>Unsaved · draft kept in this browser</UnsavedIndicator>}
                    <Button onClick={() => (clearDraft(key), navigate(back))}>
                        {dirty ? 'Discard' : 'Cancel'}
                    </Button>
                    <Button variant="primary" loading={saving} disabled={!dirty} shortcut={saveKeys} onClick={() => void save()}>
                        Save
                    </Button>
                </>
            }
        >
            <div className="flex min-h-0 flex-1 flex-col gap-16 px-16 py-16 sm:px-24">
                {stale && (
                    <Notice
                        tone="info"
                        title={`Your edit from ${absoluteTime(stale.at)} was restored`}
                        actions={
                            <Button size="sm" variant="ghost" onClick={() => (clearDraft(key), setStale(null), setText(doc?.content ?? ''))}>
                                Start from the current text
                            </Button>
                        }
                    >
                        The document has changed since, so saving it would replace those changes.
                    </Notice>
                )}
                {doc === null ? (
                    <Skeleton className="min-h-0 flex-1" />
                ) : (
                    <MarkdownEditor look="compact" mode={mobile ? 'markdown' : undefined} value={text} onChange={edit} className="min-h-[420px] flex-1" />
                )}
                <p className="type-small text-faint">Link another document with [[bundle/document]].</p>
            </div>

            <Dialog
                open={conflict !== null}
                title="This document changed while you were editing"
                message={`Someone saved revision ${conflict?.seq ?? ''} after you opened it. Reload theirs to drop your edit, or keep yours to save it over theirs as a new revision.`}
                confirmLabel="Keep mine"
                cancelLabel="Reload theirs"
                onConfirm={() => {
                    const seq = conflict?.seq
                    setConflict(null)
                    void save(seq)
                }}
                onCancel={() => {
                    if (conflict) {
                        clearDraft(key)
                        setDoc((d) => (d ? { ...d, content: conflict.content } : d))
                        setText(conflict.content)
                        setBaseSeq(conflict.seq)
                    }
                    setConflict(null)
                }}
            />
        </PageFrame>
    )
}
