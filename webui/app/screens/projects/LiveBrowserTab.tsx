import { BrowserWindow, QuoteButton } from '@vizier/design'
import { useCallback, useContext, useEffect, useId, useMemo, useRef, useState, type PointerEvent } from 'react'
import { transport, type BrowserTabChange } from '../../api/transport'
import { site } from '../../lib/browser/cards'
import { decline, handBack } from '../../lib/browser/handoff'
import { inputSender } from '../../lib/browser/input'
import { browserKey, patchBrowser, useBrowserLive, viewBrowser, watchBrowser } from '../../lib/browser/live'
import { scopeKey } from '../../lib/projects'
import { artifactText, type Reference } from '../../lib/references'
import { useProjects } from '../../stores/projects'
import { ReferringContext } from '../shared/references'
import { NoPreview, PageProblem } from './browserParts'
import { useAgentBrowsing } from './useAgentBrowsing'
import { useWorkspace } from './workspace'

/** The page takes a moment to mark what the release of the button ended. */
const MARKED_MS = 150
/** A window being resized settles before its page is laid out again. */
const RESIZE_MS = 200
/** As many as the app keeps open at once. */
const MAX_TABS = 8
const BLANK = 'about:blank'
/** Where the app serves the HTML files of projects to the browser. */
const PROJECT_PAGES = 'http://vizier-page.localhost/'

const NEEDS: Record<string, string> = { sign_in: 'Sign in to', human_check: 'Prove you are human on', file: 'Pick a file for' }

type Marked = { left: number; top: number; reference: Reference }
type Problem = { words: string; retry: () => void }

/** The browser of this conversation: the person's own, which the agent uses beside them. */
export function LiveBrowserTab() {
    const { scope, view, agentName } = useWorkspace()
    const { agentId, topicId } = scope
    const key = useMemo(() => ({ agentId, topicId }), [agentId, topicId])
    const browser = useBrowserLive((s) => s.browsers[browserKey(key)])
    const change = useProjects((s) => s.view)
    const referring = useContext(ReferringContext)
    const agent = useAgentBrowsing(key, browser)
    const [address, setAddress] = useState(view.page)
    const [problem, setProblem] = useState<Problem | null>(null)
    const [opening, setOpening] = useState(false)
    const [marked, setMarked] = useState<Marked | null>(null)
    const area = useRef<HTMLDivElement>(null)
    const card = useId()
    const live = transport.desktop?.browser

    const open = !!browser?.state && browser.state !== 'closed'
    const shown = open ? (browser.shown ?? null) : null
    const tabs = (open && browser.list) || []
    const url = open ? browser.page?.url : undefined
    const blank = url === BLANK

    useEffect(() => watchBrowser(key), [key])
    useEffect(() => () => viewBrowser(key, card, undefined), [key, card])
    // The address follows the page, wherever the person or the agent went.
    useEffect(() => {
        if (!url) return
        setAddress(url === BLANK ? '' : url)
        if (url !== BLANK) change(scope, { page: url })
    }, [url, shown, scope, change])

    const turn = useCallback(
        async (to: BrowserTabChange) => {
            if (!live) return
            setProblem(null)
            setMarked(null)
            setOpening(to.action === 'open' && to.url !== BLANK)
            try {
                await live.share(key)
                await live.tab(key, to)
            } catch (e) {
                const words = (e instanceof Error ? e.message : String(e)).replace(/^[a-z_]+: /, '')
                setProblem({ words: words || 'The page did not load.', retry: () => void turn(to) })
            } finally {
                setOpening(false)
            }
        },
        [key, live]
    )
    const go = (to: string, newTab = false) => {
        change(scope, { page: to })
        setAddress(to)
        void turn({ action: 'open', url: to, newTab })
    }

    // The page that was open here comes back, also after its browser was closed for not being used.
    const wanted = useProjects((s) => s.pageWanted[scopeKey(scope)])
    const last = useRef(wanted ? '' : view.page)
    useEffect(() => {
        if (!live) return
        let alive = true
        void live
            .share(key)
            .then(() => live.status(key))
            .then(({ open }) => {
                if (!alive) return
                const page = last.current
                last.current = ''
                if (!open && page) void turn({ action: 'open', url: page })
            })
            .catch(() => {})
        return () => {
            alive = false
        }
    }, [key, live, turn])

    // Asked for from somewhere else, such as a mockup that is kept on the web.
    useEffect(() => {
        if (!wanted || !live) return
        useProjects.getState().pageTaken(scope)
        const there = tabs.find((t) => t.url === wanted)
        // A page of the project may have changed since it was opened here.
        if (there) void turn({ action: 'switch', tab: there.tab }).then(() => (wanted.startsWith(PROJECT_PAGES) ? turn({ action: 'open', url: wanted }) : undefined))
        else go(wanted, tabs.length > 0 && tabs.length < MAX_TABS)
    }, [wanted, scope]) // eslint-disable-line react-hooks/exhaustive-deps

    const sizing = useRef<ReturnType<typeof setTimeout>>(undefined)
    useEffect(() => () => clearTimeout(sizing.current), [])
    const onPageSize = useCallback(
        (size: { width: number; height: number }) => {
            const scale = window.devicePixelRatio || 1
            viewBrowser(key, card, { width: size.width * scale, height: size.height * scale })
            clearTimeout(sizing.current)
            sizing.current = setTimeout(() => void live?.share(key, size), RESIZE_MS)
        },
        [key, card, live]
    )
    const send = useMemo(() => inputSender((input) => live?.input(key, input) ?? Promise.resolve()), [key, live])

    const agentTab = open && agent.busy ? browser.agent_tab : null
    // The page is a picture here, so what is marked in it is asked of the browser.
    const look = (e: PointerEvent) => {
        const box = area.current?.getBoundingClientRect()
        const onPage = e.target instanceof Element && e.target.closest('[role="application"]')
        if (!live || !box || !onPage) return
        const left = Math.max(8, Math.min(e.clientX - box.left, box.width - 140))
        const top = Math.max(8, e.clientY - box.top - 46)
        window.setTimeout(async () => {
            const found = await live.selection(key).catch(() => null)
            const text = found && artifactText(found.text)
            setMarked(text ? { left, top, reference: { kind: 'page', page: found.url, text } } : null)
        }, MARKED_MS)
    }

    const close = (tab: string) => {
        // Closed by hand, it does not come back.
        if (tabs.length === 1) {
            change(scope, { page: '' })
            setAddress('')
        }
        void turn({ action: 'close', tab })
    }
    const { ask } = agent
    return (
        <div ref={area} className="relative flex min-h-0 flex-1 flex-col pt-(--surface-top)" onPointerDown={() => setMarked(null)} onPointerUp={look} onWheel={() => setMarked(null)} onKeyDown={() => setMarked(null)}>
            <BrowserWindow
                className="flex-1"
                under="var(--surface-bottom)"
                atEnd={browser?.end}
                agent={agentName}
                tabs={tabs.map((t) => ({ id: t.tab, label: t.title || (t.url && t.url !== BLANK ? site(t.url).host : 'New tab'), title: t.url === BLANK ? undefined : t.url }))}
                value={shown}
                onTab={(tab) => void turn({ action: 'switch', tab })}
                onCloseTab={close}
                onNewTab={tabs.length < MAX_TABS ? () => void turn({ action: 'open', url: BLANK, newTab: true }) : undefined}
                address={address}
                onAddress={setAddress}
                onGo={(to) => go(to)}
                onNavigate={open && !blank ? (to) => send({ kind: 'nav', to }) : undefined}
                muted={open ? browser.muted : undefined}
                onToggleSound={() => {
                    patchBrowser(key, { muted: !browser?.muted })
                    void live?.mute(key, !browser?.muted)
                }}
                frame={open && browser.frame && !(opening && blank) ? { src: browser.frame.src, width: browser.frame.w, height: browser.frame.h } : undefined}
                agentTab={agentTab}
                doing={agent.doing}
                target={browser?.action?.target ?? undefined}
                onStop={agent.stop}
                ask={
                    open && ask
                        ? {
                              title: `${NEEDS[String(ask.call.args.need)] ?? 'Help with'} ${site(tabs.find((t) => t.tab === browser.agent_tab)?.url ?? '').host || 'this page'}`,
                              detail: ask.reason,
                              onDone: () => void handBack(agent.context),
                              onSkip: () => void decline(agent.context),
                          }
                        : undefined
                }
                onPageInput={send}
                onPageSize={onPageSize}
            >
                {problem ? <PageProblem problem={problem.words} onRetry={problem.retry} /> : !opening && (!open || blank) ? <NoPreview /> : undefined}
            </BrowserWindow>
            {referring && marked && (
                <div className="absolute z-20 animate-fade-in" style={{ left: marked.left, top: marked.top }} onPointerDown={(e) => e.stopPropagation()} onPointerUp={(e) => e.stopPropagation()}>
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
    )
}
