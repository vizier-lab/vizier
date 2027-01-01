import { EmptyState, FilterTabs, ReviewTabs } from '@vizier/design'
import { useCallback, useContext, useLayoutEffect, useRef } from 'react'
import { isHtml, isSpec, modeLabel, modesOf, scopeKey, type ReviewMode } from '../../../lib/projects'
import { artifactText, linesOf } from '../../../lib/references'
import { editKey, useProjects } from '../../../stores/projects'
import { QuoteSelection } from '../../chat/QuoteSelection'
import { ReferringContext } from '../../shared/references'
import { baseName, useWorkspace } from '../workspace'
import { DiffDocument, FileDocument, MarkdownDocument } from './documents'
import { HtmlDocument } from './HtmlDocument'
import { MockupBar } from './mockups'
import { StructuredDocument } from './StructuredDocument'
import { StructuredSpecView } from './StructuredSpecView'

/** Where each document was left, so going to the chat and back, or a file changing, keeps the place. */
const places = new Map<string, number>()

/** The files open for review, one at a time, each shown its own way. Selected words can be quoted in the message. */
export function ReviewSurface() {
    const { scope, view } = useWorkspace()
    const { files, active } = view.review
    const { view: change, closeFile, setMode } = useProjects.getState()
    const edits = useProjects((s) => s.edits)
    const open = files.find((f) => f.path === active)
    const scroller = useRef<HTMLDivElement>(null)
    const place = `${scopeKey(scope)}:${open?.path}:${open?.mode}`
    const referring = useContext(ReferringContext)

    const settle = useCallback(() => {
        const el = scroller.current
        if (el) el.scrollTop = places.get(place) ?? 0
    }, [place])
    useLayoutEffect(settle, [settle])

    const path = open?.path
    const read = useCallback(
        (range: Range) => {
            const text = path && artifactText(document.getSelection()?.toString() ?? '')
            const lines = text ? linesOf(range) : undefined
            return text ? { kind: 'artifact' as const, path, ...(lines ? { lines } : {}), text } : null
        },
        [path]
    )

    if (!open)
        return (
            <div className="flex min-h-0 flex-1 items-center justify-center px-24 pt-(--surface-top) pb-(--surface-bottom)">
                <EmptyState icon="file-text" title="Nothing open for review" message="Open a file or a spec from the panel on the right. What you select in it can be quoted in your message." />
            </div>
        )

    const modes = modesOf(open.path)
    return (
        <div className="flex min-h-0 flex-1 flex-col pt-(--surface-top)">
            <ReviewTabs
                aria-label="Open files"
                className="shrink-0 px-16 pb-8 sm:px-24"
                tabs={files.map((f) => ({ id: f.path, label: baseName(f.path), title: f.path, unsaved: editKey(scope, f.path) in edits }))}
                value={open.path}
                onChange={(next) => change(scope, (v) => ({ review: { ...v.review, active: next } }))}
                onClose={(gone) => closeFile(scope, gone)}
                trailing={
                    <FilterTabs<ReviewMode>
                        aria-label={`How ${baseName(open.path)} is shown`}
                        options={modes.map((value) => ({ value, label: modeLabel(open.path, value) }))}
                        value={open.mode}
                        onChange={(mode) => setMode(scope, open.path, mode)}
                    />
                }
            />
            {isHtml(open.path) && <MockupBar key={open.path} path={open.path} />}
            <div className="relative flex min-h-0 flex-1 flex-col">
                <div
                    ref={scroller}
                    className="flex min-h-0 flex-1 flex-col overflow-y-auto border-t border-border"
                    onScroll={(e) => e.target === e.currentTarget && places.set(place, e.currentTarget.scrollTop)}
                >
                    {open.mode === 'structured' ? (
                        isSpec(open.path) ? <StructuredSpecView path={open.path} onReady={settle} /> : <StructuredDocument path={open.path} onReady={settle} />
                    ) : open.mode === 'diff' ? (
                        <DiffDocument path={open.path} onReady={settle} />
                    ) : open.mode === 'preview' && isHtml(open.path) ? (
                        <HtmlDocument path={open.path} onReady={settle} />
                    ) : open.mode === 'preview' ? (
                        <MarkdownDocument path={open.path} onReady={settle} />
                    ) : (
                        <FileDocument path={open.path} onReady={settle} />
                    )}
                    <div aria-hidden className="h-(--surface-bottom) shrink-0" />
                </div>
                {referring && <QuoteSelection scroller={scroller} topInset={0} onQuote={referring.refer} read={read} label="Quote" />}
            </div>
        </div>
    )
}
