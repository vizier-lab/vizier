import { BrowserCard, DotLoader, QuoteButton } from '@vizier/design'
import { useCallback, useContext, useEffect, useId, useMemo, useRef, useState, type PointerEvent } from 'react'
import { transport } from '../../api/transport'
import { site } from '../../lib/browser/cards'
import { inputSender } from '../../lib/browser/input'
import { browserKey, patchBrowser, useBrowserLive, viewBrowser, watchBrowser } from '../../lib/browser/live'
import { scopeKey } from '../../lib/projects'
import { artifactText, type Reference } from '../../lib/references'
import { topicKey } from '../../stores/connection'
import { useProjects } from '../../stores/projects'
import { useTurns } from '../../stores/turns'
import { ReferringContext } from '../shared/references'
import { AddressBar, NoPreview, PageProblem } from './browserParts'
import { useWorkspace } from './workspace'

/** The page takes a moment to mark what the release of the button ended. */
const MARKED_MS = 150

type Marked = { left: number; top: number; reference: Reference }

/** The browser of this conversation, which the person and the agent take turns with. */
export function LiveBrowserTab() {
    const { scope, view } = useWorkspace()
    const { agentId, topicId } = scope
    const key = useMemo(() => ({ agentId, topicId }), [agentId, topicId])
    const browser = useBrowserLive((s) => s.browsers[browserKey(key)])
    const running = useTurns((s) => (s.topics[topicKey(agentId, topicId)]?.phase ?? 'idle') !== 'idle')
    const change = useProjects((s) => s.view)
    const referring = useContext(ReferringContext)
    const url = browser?.page?.url
    const [address, setAddress] = useState(url ?? view.page)
    const [problem, setProblem] = useState<string | null>(null)
    const [opening, setOpening] = useState(false)
    const [marked, setMarked] = useState<Marked | null>(null)
    const area = useRef<HTMLDivElement>(null)
    const card = useId()

    useEffect(() => watchBrowser(key), [key])
    useEffect(() => () => viewBrowser(key, card, undefined), [key, card])
    // The address follows the page, wherever the person or the agent went.
    useEffect(() => {
        if (!url) return
        setAddress(url)
        change(scope, { page: url })
    }, [url, scope, change])

    const live = transport.desktop?.browser
    const release = useCallback(async () => {
        // Marked first, so the change is not read as the person closing the window.
        patchBrowser(key, { state: 'idle', releasedHere: true })
        await live?.handBack(key)
    }, [key, live])
    const take = useCallback(async () => {
        await live?.takeOver(key)
        patchBrowser(key, { state: 'driving', releasedHere: false })
    }, [key, live])

    const go = async (to: string) => {
        if (!live || !to) return
        setProblem(null)
        setMarked(null)
        setOpening(true)
        change(scope, { page: to })
        try {
            if (browser?.state === 'driving') await release()
            const answer = await live.call(key, 'open', { url: to }, `person-${Date.now()}`)
            if (answer.error) throw new Error(answer.error.replace(/^[a-z_]+: /, ''))
            // They came to look at it themselves, unless the agent is at work in it.
            if (!running) await take()
        } catch (e) {
            setProblem(e instanceof Error ? e.message : 'The page did not load.')
        } finally {
            setOpening(false)
        }
    }

    // Asked for from somewhere else, such as a mockup that is kept on the web.
    const wanted = useProjects((s) => s.pageWanted[scopeKey(scope)])
    useEffect(() => {
        if (!wanted) return
        useProjects.getState().pageTaken(scope)
        void go(wanted)
    }, [wanted, scope]) // eslint-disable-line react-hooks/exhaustive-deps

    const send = useMemo(() => inputSender((input) => live?.input(key, input) ?? Promise.resolve()), [key, live])

    // The page is a picture here, so what is marked in it is asked of the browser.
    const look = (e: PointerEvent) => {
        const box = area.current?.getBoundingClientRect()
        if (!live || !box || browser?.state !== 'driving') return
        const left = Math.max(8, Math.min(e.clientX - box.left, box.width - 140))
        const top = Math.max(8, e.clientY - box.top - 46)
        window.setTimeout(async () => {
            const found = await live.selection(key).catch(() => null)
            const text = found && artifactText(found.text)
            setMarked(text ? { left, top, reference: { kind: 'page', page: found.url, text } } : null)
        }, MARKED_MS)
    }

    const open = !!browser?.state && browser.state !== 'closed'
    const at = site(url ?? view.page)
    return (
        <div className="flex min-h-0 flex-1 flex-col pt-(--surface-top)">
            <AddressBar url={url} address={address} onAddress={setAddress} onGo={(to) => void go(to)} />
            <div ref={area} className="relative flex min-h-0 flex-1 flex-col">
                <div className="flex min-h-0 flex-1 flex-col overflow-y-auto border-t border-border px-16 pt-16 sm:px-24" onPointerDown={() => setMarked(null)} onPointerUp={look} onWheel={() => setMarked(null)} onKeyDown={(e) => e.key === 'Escape' && setMarked(null)}>
                    {problem ? (
                        <PageProblem problem={problem} onRetry={() => void go(view.page)} />
                    ) : open ? (
                        <BrowserCard
                            state={browser.state as Exclude<typeof browser.state, 'closed' | undefined>}
                            host={at.host}
                            path={at.path}
                            tabs={browser.tabs}
                            muted={browser.muted}
                            onToggleSound={() => {
                                patchBrowser(key, { muted: !browser.muted })
                                void live?.mute(key, !browser.muted)
                            }}
                            frame={browser.frame && { src: browser.frame.src, width: browser.frame.w, height: browser.frame.h }}
                            target={browser.action?.target ?? undefined}
                            ask={browser.state === 'waiting' ? { title: 'The agent needs you here' } : undefined}
                            // What the agent asked for is answered where it asked.
                            onTakeOver={() => (browser.state === 'waiting' ? change(scope, { main: 'chat' }) : void take())}
                            onHandBack={() => void release()}
                            onPageInput={send}
                            onNavigate={(to) => send({ kind: 'nav', to })}
                            onClose={() => void live?.close(key)}
                            onViewSize={(size) => viewBrowser(key, card, size)}
                        />
                    ) : opening ? (
                        <div className="my-auto flex justify-center">
                            <DotLoader label="Loading the page" />
                        </div>
                    ) : (
                        <NoPreview />
                    )}
                    <div aria-hidden className="h-(--surface-bottom) shrink-0" />
                </div>
                {referring && marked && (
                    <div className="absolute z-20 animate-fade-in" style={{ left: marked.left, top: marked.top }}>
                        <QuoteButton
                            onClick={() => {
                                referring.refer(marked.reference)
                                setMarked(null)
                            }}
                        >
                            Quote
                        </QuoteButton>
                    </div>
                )}
            </div>
        </div>
    )
}
