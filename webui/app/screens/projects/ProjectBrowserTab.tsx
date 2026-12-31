import { Button, DotLoader, EmptyState, IconButton, TextField } from '@vizier/design'
import { useCallback, useContext, useEffect, useRef, useState } from 'react'
import { artifactText } from '../../lib/references'
import type { ProjectPage } from '../../lib/projects'
import { projectHost, useProjects } from '../../stores/projects'
import { QuoteSelection } from '../chat/QuoteSelection'
import { Markdown } from '../shared/Markdown'
import { ReferringContext } from '../shared/references'
import { useWorkspace } from './workspace'

/** What the project serves while it runs, beside the conversation about it. Words selected in it can be quoted. */
export function ProjectBrowserTab() {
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
                const found = await (await projectHost()).page({ agentId, projectId, topicId }, url)
                if (mine === asked.current) setPage(found)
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
            <form
                className="flex shrink-0 items-center gap-8 px-16 pb-8 sm:px-24"
                onSubmit={(e) => {
                    e.preventDefault()
                    void go(address.trim())
                }}
            >
                <div className="min-w-0 flex-1">
                    <TextField mono aria-label="Address" placeholder="localhost:3000" autoComplete="off" autoCapitalize="off" spellCheck={false} value={address} onChange={(e) => setAddress(e.target.value)} />
                </div>
                <IconButton type="submit" icon={page && address.trim() === page.url ? 'refresh' : 'arrow-right'} aria-label={page && address.trim() === page.url ? 'Reload' : 'Go'} disabled={!address.trim()} />
            </form>
            <div className="relative flex min-h-0 flex-1 flex-col">
                <div ref={scroller} className="flex min-h-0 flex-1 flex-col overflow-y-auto border-t border-border">
                    {loading ? (
                        <div className="my-auto flex justify-center">
                            <DotLoader label="Loading the page" />
                        </div>
                    ) : problem ? (
                        <EmptyState
                            kind="error"
                            className="m-auto"
                            title="The page didn’t load"
                            message={`${problem} Check that the project’s server is running, then try again.`}
                            action={
                                <Button icon="refresh" onClick={() => void go(view.page)}>
                                    Try again
                                </Button>
                            }
                        />
                    ) : page ? (
                        <article aria-label={page.title} className="mx-auto w-full max-w-3xl px-16 py-20 sm:px-24">
                            <Markdown size="document">{page.text}</Markdown>
                        </article>
                    ) : (
                        <EmptyState
                            icon="globe"
                            className="m-auto"
                            title="No preview open"
                            message="Start the project’s dev server, or ask for it in your message, then enter its address above."
                        />
                    )}
                    <div aria-hidden className="h-(--surface-bottom) shrink-0" />
                </div>
                {referring && <QuoteSelection scroller={scroller} topInset={0} onQuote={referring.refer} read={read} label="Quote" />}
            </div>
        </div>
    )
}
