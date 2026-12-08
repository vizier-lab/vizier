// What an open browser shows right now: its state and the latest picture of its page. Held in
// memory only, and fed while a card for it is on screen.

import { create } from 'zustand'
import { transport, type BrowserFrame, type BrowserKey, type BrowserPage, type BrowserState, type BrowserTarget } from '../../api/transport'

export type LiveBrowser = {
    state?: BrowserState
    page?: BrowserPage | null
    tabs?: number
    frame?: { src: string; w: number; h: number }
    action?: { callId: string; action: string; target?: BrowserTarget | null }
    /** Taking over shows the browser inside the app. */
    docks?: boolean
    /** The panel showing the browser the person drives is open in this window. */
    panel?: boolean
    /** This window gave the browser back itself, so the change is not the person closing it. */
    releasedHere?: boolean
}

/** How often to look for a browser that is not open yet. */
const RETRY_MS = 1000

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
            return { ...live, frame: { src: `data:${frame.mime ?? 'image/jpeg'};base64,${frame.jpeg}`, w: frame.w, h: frame.h } }
        case 'action':
            return { ...live, action: { callId: frame.call_id, action: frame.action, target: frame.target } }
        case 'state':
            // A closed browser keeps nothing to show.
            if (frame.state === 'closed') return { state: 'closed' }
            return { ...live, state: frame.state, page: frame.page ?? live.page, tabs: frame.tabs ?? live.tabs, docks: frame.docks ?? live.docks }
    }
}

type Watcher = { cards: number; stop?: () => void; timer?: ReturnType<typeof setTimeout> }

const watchers = new Map<string, Watcher>()

async function connect(key: BrowserKey, watcher: Watcher) {
    const browser = transport.desktop?.browser
    const id = browserKey(key)
    if (!browser || watchers.get(id) !== watcher) return
    const retry = () => {
        if (watchers.get(id) === watcher) watcher.timer = setTimeout(() => void connect(key, watcher), RETRY_MS)
    }
    try {
        const watch = await browser.watch(key, (frame) => {
            const live = applyFrame(liveBrowser(key) ?? {}, frame)
            useBrowserLive.setState((s) => ({ browsers: { ...s.browsers, [id]: live } }))
            // The next browser of this conversation is looked for again.
            if (frame.kind === 'state' && frame.state === 'closed') retry()
        })
        if (watchers.get(id) !== watcher) return watch.stop()
        if (watch.watching) {
            watcher.stop = watch.stop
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
        held.stop?.()
        if (watchers.get(id) === held) watchers.delete(id)
    }
}
