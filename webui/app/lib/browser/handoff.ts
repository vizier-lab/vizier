// Taking the browser over, and giving it back. The state of a request for the person is saved on
// its call, so a reload and other devices see the same card.

import { transport, type BrowserKey, type BrowserState } from '../../api/transport'
import type { Ask, Handoff } from './cards'
import { liveBrowser, patchBrowser } from './live'

// The agent reads these as the person's own words, so each says who has the browser now.
export const HANDED_BACK = 'I’m done with the browser. It’s yours again, carry on.'
export const DECLINED = 'I won’t take over the browser. Carry on without that step.'

/** What the flows need of the conversation: the call they answer and how to speak to the agent. */
export type HandoffContext = {
    key: BrowserKey
    /** The agent's request for the person, if this turn made one. */
    ask?: Ask
    /** Save the request's state (client tools protocol §6). */
    saveState(state: unknown): void
    /** Start the agent's next turn (client tools protocol §5). */
    sendEvent(text: string, data?: unknown): void
    /** Stop the turn that is running, if one is. */
    stopTurn(): void
}

export type CardMode = 'working' | 'idle' | 'waiting' | 'driving' | 'closed'

/**
 * What the card shows. The live browser says whether it is open and who has it; the saved request
 * says that the agent is waiting, which outlives a moment where the browser reads as idle.
 */
export function cardMode(browser: BrowserState | undefined, handoff: Handoff | undefined, running: boolean): CardMode {
    if (browser === 'closed') return 'closed'
    if (browser === 'driving') return 'driving'
    if (handoff === 'waiting' || browser === 'waiting') return 'waiting'
    if (browser === 'working' || running) return 'working'
    return 'idle'
}

/** The person closed the browser window themselves, or sent a message while in it. */
export const wasReleased = (before: BrowserState | undefined, after: BrowserState | undefined) =>
    before === 'driving' && (after === 'idle' || after === 'working')

function save(ctx: HandoffContext, handoff: Handoff) {
    if (!ctx.ask) return
    ctx.saveState({ ...(ctx.ask.call.state as object), reason: ctx.ask.reason, handoff, at: new Date().toISOString() })
}

export async function takeOver(ctx: HandoffContext) {
    const browser = transport.desktop?.browser
    if (!browser) return
    // The agent and the person never use the window at once.
    ctx.stopTurn()
    await browser.takeOver(ctx.key)
    patchBrowser(ctx.key, { state: 'driving', releasedHere: false })
    save(ctx, 'driving')
}

/** Tell the agent the person is done, with the page they left. */
export function reportHandedBack(ctx: HandoffContext, page: { url: string; title: string } | null | undefined) {
    save(ctx, 'handed_back')
    ctx.sendEvent(HANDED_BACK, page ? { url: page.url, title: page.title } : {})
}

export async function handBack(ctx: HandoffContext) {
    const browser = transport.desktop?.browser
    if (!browser) return
    // Marked first, so the state change this causes is not read as the person closing the window.
    patchBrowser(ctx.key, { state: 'idle', releasedHere: true })
    const { page } = await browser.handBack(ctx.key)
    reportHandedBack(ctx, page)
}

/** `elsewhere`: the browser the agent asked about is not on this device. */
export async function decline(ctx: HandoffContext, elsewhere = !transport.desktop?.browser) {
    const browser = elsewhere ? undefined : transport.desktop?.browser
    if (browser) await browser.handBack(ctx.key)
    // Elsewhere there is only the saved request to go by: one that was answered meanwhile stands.
    else if ((ctx.ask?.call.state as { handoff?: Handoff } | null | undefined)?.handoff !== 'waiting') return
    save(ctx, 'declined')
    ctx.sendEvent(DECLINED, {})
}

/**
 * Before a message the person typed goes to the agent: if they are in the browser, give it back.
 * The message starts the agent's turn, so nothing more is sent. In a browser they share, the agent
 * goes on from the page they are looking at, unless it is `running` and has a page of its own.
 */
export function releaseForMessage(key: BrowserKey, running = false) {
    const browser = transport.desktop?.browser
    const live = liveBrowser(key)
    if (browser && live?.shared) {
        if (!running) void browser.handBack(key)
        return
    }
    if (!browser || live?.state !== 'driving') return
    patchBrowser(key, { state: 'idle', releasedHere: true })
    void browser.handBack(key)
}

export { save as saveHandoff }
