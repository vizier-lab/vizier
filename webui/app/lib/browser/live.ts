// What an open browser shows right now: its state and the latest picture of its page. Held in
// memory only, and fed while a card for it is on screen.

import { create } from 'zustand'
import {
    transport,
    type BrowserFrame,
    type BrowserKey,
    type BrowserPage,
    type BrowserState,
    type BrowserTarget,
    type BrowserViewSize,
    type SharedBrowser,
} from '../../api/transport'

export type LiveBrowser = {
    state?: BrowserState
    page?: BrowserPage | null
    tabs?: number
    muted?: boolean
    frame?: { src: string; w: number; h: number }
    action?: { callId: string; action: string; target?: BrowserTarget | null }
    /** This window gave the browser back itself, so the change is not the person closing it. */
    releasedHere?: boolean
} & SharedBrowser

/** How often to look for a browser that is not open yet. */
const RETRY_MS = 1000
/** A card being resized settles before the picture is sized to it. */
const RESIZE_MS = 250

export const useBrowserLive = create<{ browsers: Record<string, LiveBrowser> }>()(() => ({ browsers: {} }))

export const browserKey = (key: BrowserKey) => `${key.agentId}/${key.topicId}`

export const liveBrowser = (key: BrowserKey): LiveBrowser | undefined => useBrowserLive.getState().browsers[browserKey(key)]

export function patchBrowser(key: BrowserKey, patch: Partial<LiveBrowser>) {
    const id = browserKey(key)
    useBrowserLive.setState((s) => ({ browsers: { ...s.browsers, [id]: { ...s.browsers[id], ...patch } } }))
}

/** What one frame of the watch changes. */
export function applyFrame(live: LiveBrowser, frame: BrowserFrame): LiveBrowser {
    switch (frame.kind) {
        case 'frame':
            // The last picture of a tab they already left.
            if (live.shown && frame.tab && frame.tab !== live.shown) return live
            return { ...live, frame: { src: `data:${frame.mime ?? 'image/jpeg'};base64,${frame.jpeg}`, w: frame.w, h: frame.h } }
        case 'action':
            return { ...live, action: { callId: frame.call_id, action: frame.action, target: frame.target } }
        case 'state':
            // A closed browser keeps nothing to show.
            if (frame.state === 'closed') return { state: 'closed' }
            return {
                ...live,
                state: frame.state,
                page: frame.page ?? live.page,
                tabs: frame.tabs ?? live.tabs,
                muted: frame.muted ?? live.muted,
                shared: frame.shared,
                list: frame.list,
                shown: frame.shown,
                agent_tab: frame.agent_tab,
                end: frame.end,
                // Another tab's picture is not this one's.
                ...(live.shown && frame.shown !== live.shown && { frame: undefined }),
            }
    }
}

type Watcher = {
    cards: number
    stop?: () => void
    resize?: (size: BrowserViewSize) => void
    timer?: ReturnType<typeof setTimeout>
    sizing?: ReturnType<typeof setTimeout>
}

/** How large each card draws each conversation's browser, kept apart from the watch: a card can say so before its watch starts. */
const views = new Map<string, Map<string, BrowserViewSize>>()

const largestOf = (id: string) => largestView(views.get(id)?.values() ?? [])

/** The size the picture should have: the largest card's. */
export function largestView(sizes: Iterable<BrowserViewSize>): BrowserViewSize | undefined {
    let out: BrowserViewSize | undefined
    for (const size of sizes) out = { width: Math.max(out?.width ?? 0, size.width), height: Math.max(out?.height ?? 0, size.height) }
    return out
}

const watchers = new Map<string, Watcher>()

async function connect(key: BrowserKey, watcher: Watcher) {
    const browser = transport.desktop?.browser
    const id = browserKey(key)
    if (!browser || watchers.get(id) !== watcher) return
    const retry = () => {
        if (watchers.get(id) === watcher) watcher.timer = setTimeout(() => void connect(key, watcher), RETRY_MS)
    }
    try {
        const watch = await browser.watch(
            key,
            (frame) => {
                const live = applyFrame(liveBrowser(key) ?? {}, frame)
                useBrowserLive.setState((s) => ({ browsers: { ...s.browsers, [id]: live } }))
                // The next browser of this conversation is looked for again.
                if (frame.kind === 'state' && frame.state === 'closed') retry()
            },
            largestOf(id),
        )
        if (watchers.get(id) !== watcher) return watch.stop()
        if (watch.watching) {
            watcher.stop = watch.stop
            watcher.resize = watch.resize
        } else {
            patchBrowser(key, { state: 'closed', frame: undefined, action: undefined })
            retry()
        }
    } catch {
        retry()
    }
}

/** Watch a conversation's browser while a card shows it. Answers how to stop. */
export function watchBrowser(key: BrowserKey): () => void {
    const id = browserKey(key)
    let watcher = watchers.get(id)
    if (!watcher) {
        watcher = { cards: 0 }
        watchers.set(id, watcher)
        void connect(key, watcher)
    }
    watcher.cards += 1
    const held = watcher
    return () => {
        held.cards -= 1
        if (held.cards > 0) return
        clearTimeout(held.timer)
        clearTimeout(held.sizing)
        held.stop?.()
        if (watchers.get(id) === held) watchers.delete(id)
    }
}

/**
 * How large one card (`card`, stable for its life) draws a conversation's browser, in device
 * pixels, or `undefined` once it no longer does. The picture follows the largest card.
 */
export function viewBrowser(key: BrowserKey, card: string, size: BrowserViewSize | undefined) {
    const id = browserKey(key)
    const cards = views.get(id) ?? new Map<string, BrowserViewSize>()
    if (size) cards.set(card, size)
    else cards.delete(card)
    if (cards.size) views.set(id, cards)
    else views.delete(id)
    const watcher = watchers.get(id)
    if (!watcher) return
    clearTimeout(watcher.sizing)
    watcher.sizing = setTimeout(() => {
        const largest = largestOf(id)
        if (largest) watcher.resize?.(largest)
    }, RESIZE_MS)
}
