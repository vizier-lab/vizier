import { DotLoader } from '@vizier/design'
import { useCallback, useContext, useEffect, useRef, useState } from 'react'
import { transport } from '../../api/transport'
import { artifactText } from '../../lib/references'
import type { ProjectPage } from '../../lib/projects'
import { projectHost, useProjects } from '../../stores/projects'
import { QuoteSelection } from '../chat/QuoteSelection'
import { Markdown } from '../shared/Markdown'
import { ReferringContext } from '../shared/references'
import { AddressBar, NoPreview, PageProblem } from './browserParts'
import { LiveBrowserTab } from './LiveBrowserTab'
import { useWorkspace } from './workspace'

/** What the project serves while it runs, beside the conversation about it. Words selected in it can be quoted. */
export function ProjectBrowserTab() {
    return transport.desktop?.browser ? <LiveBrowserTab /> : <PageTextTab />
}

/** The page's words alone, where this window has no browser to show it in. */
function PageTextTab() {
    const { scope, view } = useWorkspace()
    const [address, setAddress] = useState(view.page)
    const [page, setPage] = useState<ProjectPage | null>(null)
    const [problem, setProblem] = useState<string | null>(null)
    const [loading, setLoading] = useState(false)
    const scroller = useRef<HTMLDivElement>(null)
    const asked = useRef(0)
    const referring = useContext(ReferringContext)

    const { agentId, projectId, topicId } = scope
    const go = useCallback(
        async (url: string) => {
            const mine = ++asked.current
            useProjects.getState().view({ agentId, projectId, topicId }, { page: url })
            setProblem(null)
            if (!url) return setPage(null)
            setLoading(true)
            try {
                const found = await (await projectHost()).page?.({ agentId, projectId, topicId }, url)
                if (mine === asked.current) setPage(found ?? null)
            } catch (e) {
                if (mine !== asked.current) return
                setPage(null)
                setProblem(e instanceof Error ? e.message : 'The page did not load.')
            } finally {
                if (mine === asked.current) setLoading(false)
            }
        },
        [agentId, projectId, topicId]
    )
    // The page that was open here comes back.
    useEffect(() => {
        if (view.page) void go(view.page)
        return () => void asked.current++
    }, [go]) // eslint-disable-line react-hooks/exhaustive-deps

    const url = page?.url
    const read = useCallback(() => {
        const text = url && artifactText(document.getSelection()?.toString() ?? '')
        return text ? { kind: 'page' as const, page: url, text } : null
    }, [url])

    return (
        <div className="flex min-h-0 flex-1 flex-col pt-(--surface-top)">
            <AddressBar url={page?.url} address={address} onAddress={setAddress} onGo={(url) => void go(url)} />
            <div className="relative flex min-h-0 flex-1 flex-col">
                <div ref={scroller} className="relative flex min-h-0 flex-1 flex-col overflow-y-auto border-t border-border">
                    {loading ? (
                        <div className="my-auto flex justify-center">
                            <DotLoader label="Loading the page" />
                        </div>
                    ) : problem ? (
                        <PageProblem problem={problem} onRetry={() => void go(view.page)} />
                    ) : page ? (
                        <article aria-label={page.title} className="mx-auto w-full max-w-3xl px-16 py-20 sm:px-24">
                            <Markdown size="document">{page.text}</Markdown>
                        </article>
                    ) : (
                        <NoPreview />
                    )}
                    <div aria-hidden className="h-(--surface-bottom) shrink-0" />
                </div>
                {referring && <QuoteSelection scroller={scroller} topInset={0} onQuote={referring.refer} read={read} label="Quote" />}
            </div>
        </div>
    )
}
