// What a turn's browser calls say: the pages it visited, whether it is waiting for the person,
// and how its last action reads. Everything here comes from the stored calls, so a reload shows
// the same.

import type { ClientCallView } from '../../api/frames'

export type PageRecord = {
    title: string
    url: string
    /** When the agent got there. */
    at?: string
    /** The conversation file holding a picture of it. */
    picture?: string
}

export type Handoff = 'waiting' | 'driving' | 'handed_back' | 'declined' | 'closed'

export type Ask = { call: ClientCallView; handoff: Handoff; reason: string }

type Result = {
    page?: { url?: unknown; title?: unknown }
    picture?: unknown
}

const resultOf = (call: ClientCallView): Result =>
    call.outcome?.status === 'ok' && call.outcome.result && typeof call.outcome.result === 'object' ? (call.outcome.result as Result) : {}

const text = (value: unknown) => (typeof value === 'string' ? value : '')

/** One entry per page the calls arrived at, in order. */
export function pageRecords(calls: ClientCallView[]): PageRecord[] {
    const records: PageRecord[] = []
    for (const call of calls) {
        const result = resultOf(call)
        const url = text(result.page?.url)
        if (!url || url === 'about:blank') continue
        const title = text(result.page?.title)
        const picture = text(result.picture) || undefined
        const last = records[records.length - 1]
        if (last?.url === url) {
            records[records.length - 1] = { ...last, title: title || last.title, picture: picture ?? last.picture }
        } else {
            records.push({ title, url, at: call.at, picture })
        }
    }
    return records
}

/** The turn's latest request for the person, if it made one. */
export function lastAsk(calls: ClientCallView[]): Ask | undefined {
    for (let i = calls.length - 1; i >= 0; i--) {
        const call = calls[i]
        if (call.tool !== 'ask_person' || call.outcome?.status === 'error') continue
        const state = (call.state ?? {}) as { handoff?: Handoff; reason?: unknown }
        return { call, handoff: state.handoff ?? 'waiting', reason: text(state.reason) || text(call.args.reason) }
    }
    return undefined
}

/** The agent asked and the person has not finished. */
export function isWaiting(calls: ClientCallView[]): boolean {
    const handoff = lastAsk(calls)?.handoff
    // The agent is still waiting while the person has the browser.
    return handoff === 'waiting' || handoff === 'driving'
}

/** Whether the turn itself closed its browser. */
export function closedByAgent(calls: ClientCallView[]): boolean {
    const last = calls[calls.length - 1]
    return last?.tool === 'close' && last.outcome?.status === 'ok'
}

export function site(url: string): { host: string; path: string } {
    try {
        const parsed = new URL(url)
        const path = `${parsed.pathname}${parsed.search}`
        return { host: parsed.host || url, path: path === '/' ? '' : path }
    } catch {
        return { host: url, path: '' }
    }
}

const short = (value: string, length = 40) => (value.length > length ? `${value.slice(0, length - 1)}…` : value)

/** A call as the card captions it, worded like the activity trail. */
export function caption(call: ClientCallView): string {
    const args = call.args
    switch (call.tool) {
        case 'open':
            return `Opening ${short(site(text(args.url).includes('://') ? text(args.url) : `https://${text(args.url)}`).host)}`
        case 'go':
            return args.to === 'reload' ? 'Reloading the page' : `Going ${text(args.to)}`
        case 'read':
            return 'Reading the page'
        case 'wait':
            return args.for === 'download' ? 'Waiting for the download' : 'Waiting for the page'
        case 'screenshot':
            return 'Taking a picture of the page'
        case 'tabs':
            return args.action === 'list' ? 'Looking at the tabs' : args.action === 'close' ? 'Closing a tab' : 'Switching tabs'
        case 'ask_person':
            return 'Waiting for you'
        case 'close':
            return 'Closing the browser'
        case 'act':
            switch (args.action) {
                case 'type':
                    return `Typing “${short(text(args.text))}”`
                case 'select':
                    return `Choosing “${short(text(args.text))}”`
                case 'key':
                    return `Pressing ${text(args.key)}`
                case 'scroll':
                    return 'Scrolling'
                case 'hover':
                    return 'Pointing'
                default:
                    return 'Clicking'
            }
        default:
            return 'Using the browser'
    }
}
