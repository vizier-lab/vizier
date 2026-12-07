import { describe, expect, it } from 'vitest'
import type { ClientCallView } from '../../api/frames'
import { caption, closedByAgent, lastAsk, pageRecords, site, isWaiting } from './cards'

let n = 0
const call = (tool: string, args: Record<string, unknown> = {}, result?: unknown, more: Partial<ClientCallView> = {}): ClientCallView => ({
    callId: `c${n++}`,
    name: `browser_${tool}`,
    category: 'browser',
    tool,
    args,
    outcome: result === undefined ? { status: 'pending' } : { status: 'ok', result },
    live: false,
    ...more,
})

const page = (url: string, title = '', picture?: string) => ({ page: { url, title }, ...(picture ? { picture } : {}) })

describe('page records', () => {
    it('keeps one entry per page arrived at, with its newest title and picture', () => {
        const calls = [
            call('open', {}, page('https://fares.example/', 'Where to next?', 'page-1.png'), { at: '2026-12-08T10:00:00Z' }),
            call('read', {}, page('https://fares.example/', 'Where to next?')),
            call('act', {}, page('https://fares.example/search', 'Searching')),
            call('screenshot', {}, page('https://fares.example/search', '3 flights', 'page-2.png')),
            call('open', {}),
        ]
        expect(pageRecords(calls)).toEqual([
            { url: 'https://fares.example/', title: 'Where to next?', at: '2026-12-08T10:00:00Z', picture: 'page-1.png' },
            { url: 'https://fares.example/search', title: '3 flights', at: undefined, picture: 'page-2.png' },
        ])
    })
})

describe('the request for the person', () => {
    it('is waiting until its saved state says otherwise', () => {
        const ask = call('ask_person', { reason: 'Sign in please' }, { status: 'waiting' })
        expect(lastAsk([ask])).toMatchObject({ handoff: 'waiting', reason: 'Sign in please' })
        expect(lastAsk([{ ...ask, state: { handoff: 'declined' } }])?.handoff).toBe('declined')
        expect(lastAsk([call('read', {}, page('https://a.example/'))])).toBeUndefined()
    })

    it('keeps the turn waiting while the person drives', () => {
        const ask = call('ask_person', { reason: 'Sign in please' }, { status: 'waiting' })
        expect(isWaiting([ask])).toBe(true)
        expect(isWaiting([{ ...ask, state: { handoff: 'driving' } }])).toBe(true)
        expect(isWaiting([{ ...ask, state: { handoff: 'handed_back' } }])).toBe(false)
    })

    it('knows when the turn closed its own browser', () => {
        expect(closedByAgent([call('open', {}, page('https://a.example/')), call('close', {}, { closed: true })])).toBe(true)
        expect(closedByAgent([call('close', {}, { closed: true }), call('open', {}, page('https://a.example/'))])).toBe(false)
    })
})

describe('captions and addresses', () => {
    it('words an action as the trail would', () => {
        expect(caption(call('act', { action: 'type', text: 'Singapore' }))).toBe('Typing “Singapore”')
        expect(caption(call('open', { url: 'fares.example/search' }))).toBe('Opening fares.example')
        expect(caption(call('go', { to: 'back' }))).toBe('Going back')
    })

    it('splits an address into the site and the quieter rest', () => {
        expect(site('https://fares.example/')).toEqual({ host: 'fares.example', path: '' })
        expect(site('https://fares.example/s?q=1')).toEqual({ host: 'fares.example', path: '/s?q=1' })
        expect(site('not an address')).toEqual({ host: 'not an address', path: '' })
    })
})
