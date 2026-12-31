// @vitest-environment happy-dom
import { act } from 'react'
import { createRoot, type Root } from 'react-dom/client'
import { MemoryRouter } from 'react-router'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import type { ChatMessage } from '../../api/frames'
import { emptyTopic } from '../../lib/frames'
import type { HistoryPoint } from '../../lib/prompts'
import { MessageList } from './MessageList'

vi.mock('../../api/transport', () => ({ isDesktop: false, transport: { authMode: 'http' } }))
// Link targets are resolved over the network; a reply with no links never needs them.
vi.mock('../../stores/linkTargets', () => ({ useLinkTargets: (pick: (s: unknown) => unknown) => pick({ loaded: {}, refresh: () => Promise.resolve(), resolve: () => Promise.resolve({}) }) }))

const session = { agent_id: 'oz', channel: 'vizier-webui', topic: 't' }

const said = (uid: string, text: string): ChatMessage => ({
    uid,
    timestamp: '2026-10-23T10:00:00Z',
    vizier_session: session,
    content: { Request: { timestamp: '2026-10-23T10:00:00Z', user: 'me', content: { chat: text } } },
})

let host: HTMLDivElement
let root: Root

beforeEach(() => {
    // happy-dom's animations reject when cancelled on unmount; without them motion animates in JS.
    Object.defineProperty(Element.prototype, 'animate', { value: undefined, configurable: true })
    ;(globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true
    host = document.body.appendChild(document.createElement('div'))
    root = createRoot(host)
})
afterEach(() => {
    act(() => root.unmount())
    host.remove()
})

const draw = (entries: ChatMessage[], props: Partial<Parameters<typeof MessageList>[0]>) =>
    act(() => {
        root.render(
            <MemoryRouter>
                <MessageList
                    state={{ ...emptyTopic(session), entries }}
                    agent={{ id: 'oz', name: 'Oz' }}
                    hasOlder={false}
                    loadingOlder={false}
                    onLoadOlder={() => {}}
                    onReact={() => {}}
                    {...props}
                />
            </MemoryRouter>
        )
    })

const marked = () => [...host.querySelectorAll('[data-found]')].map((n) => n.getAttribute('data-history-uid'))

describe('the days of a conversation', () => {
    const on = (uid: string, d: Date): ChatMessage => {
        const m = said(uid, uid)
        m.timestamp = d.toISOString()
        m.content.Request!.timestamp = m.timestamp
        return m
    }
    const noon = (daysAgo: number) => {
        const d = new Date()
        d.setHours(12, 0, 0, 0)
        d.setDate(d.getDate() - daysAgo)
        return d
    }
    const days = () => [...host.querySelectorAll('[role=separator]')].map((n) => n.textContent)

    it('are named where one begins, once each', () => {
        draw([on('a', noon(1)), on('b', noon(1)), on('c', noon(0))], {})
        expect(days()).toEqual(['Yesterday', 'Today'])
    })

    it('go unnamed when there is only today', () => {
        draw([on('a', noon(0)), on('b', noon(0))], {})
        expect(days()).toEqual([])
    })
})

describe('a message just sent', () => {
    it('stays the same element when the stored one takes its place', () => {
        const sent = '2026-10-23T10:00:00.120Z'
        const drawn = said('live-req-1', 'hello')
        drawn.content.Request!.timestamp = sent
        const stored = said('u1', 'hello')
        stored.content.Request!.client_timestamp = sent
        draw([drawn], {})
        const before = host.querySelector('[data-bubble]')
        draw([stored], {})
        expect(host.querySelector('[data-history-uid="u1"] [data-bubble]')).toBe(before)
    })
})

describe('opening a long conversation', () => {
    const long = (prefix: string) => Array.from({ length: 30 }, (_, i) => said(`${prefix}${i}`, `message ${i}`))
    const uids = () => [...host.querySelectorAll('[data-history-uid]')].map((n) => n.getAttribute('data-history-uid'))

    it('draws the newest messages first, then all of them in order', () => {
        const sizes: number[] = []
        const seen = new MutationObserver(() => {})
        seen.observe(host, { childList: true, subtree: true })
        draw(long('a'), { topicId: 'a' })
        // What each commit added: the first one holds only the newest.
        for (const r of seen.takeRecords()) for (const n of r.addedNodes) if (n instanceof HTMLElement) sizes.push(n.querySelectorAll('[data-history-uid]').length)
        seen.disconnect()
        expect(uids()).toEqual(long('a').map((e) => e.uid))
        // The first commit's tree is one node; the 20 older messages are added one by one after it.
        expect(sizes.filter((n) => n === 1)).toHaveLength(20)
    })

    it('draws the next conversation in full too', () => {
        draw(long('a'), { topicId: 'a' })
        draw(long('b'), { topicId: 'b' })
        expect(uids()).toEqual(long('b').map((e) => e.uid))
    })

    it('reaches an old message at once, and stays in full after', () => {
        const onJumped = vi.fn()
        draw(long('a'), { topicId: 'a', jump: { uid: 'a2' }, onJumped })
        expect(marked()).toEqual(['a2'])
        expect(onJumped).toHaveBeenCalledTimes(1)
        draw(long('a'), { topicId: 'a' })
        expect(uids()).toHaveLength(30)
    })
})

describe('opening at a message', () => {
    it('marks an entry that is already on the page, once', () => {
        const onJumped = vi.fn()
        draw([said('a', 'first'), said('b', 'second')], { jump: { uid: 'a' }, onJumped })
        expect(marked()).toEqual(['a'])
        expect(onJumped).toHaveBeenCalledTimes(1)
    })

    it('loads back to an entry that is not on the page yet, then marks it', () => {
        const onJumped = vi.fn()
        const onLoadThrough = vi.fn(async (_: HistoryPoint) => {})
        const jump = { uid: 'old', time: '2026-10-01T09:00:00Z' }
        draw([said('b', 'second')], { jump, onJumped, onLoadThrough, hasOlder: true })
        expect(onLoadThrough).toHaveBeenCalledWith({ uid: 'old', timestamp: jump.time })
        expect(onJumped).not.toHaveBeenCalled()
        draw([said('old', 'older'), said('b', 'second')], { jump, onJumped, onLoadThrough, hasOlder: true })
        expect(marked()).toEqual(['old'])
        expect(onJumped).toHaveBeenCalledTimes(1)
        expect(onLoadThrough).toHaveBeenCalledTimes(1)
    })

    it('walks back through older pages when the time is not known', () => {
        const onLoadOlder = vi.fn()
        draw([said('b', 'second')], { jump: { uid: 'old' }, hasOlder: true, onLoadOlder })
        expect(onLoadOlder).toHaveBeenCalled()
        expect(marked()).toEqual([])
    })

    it('gives up on an entry that is gone, marking nothing', () => {
        const onJumped = vi.fn()
        draw([said('b', 'second')], { jump: { uid: 'gone' }, onJumped })
        expect(marked()).toEqual([])
        expect(onJumped).toHaveBeenCalledTimes(1)
    })
})

describe('a reply given during a call', () => {
    const spokenTo: ChatMessage = {
        ...said('q', ''),
        content: { Request: { timestamp: '2026-10-23T10:00:00Z', user: 'me', spoken: true, content: { chat: 'How is it?' } } },
    }
    const answer = (uid: string): ChatMessage => ({
        ...said(uid, ''),
        content: { Response: { timestamp: '2026-10-23T10:00:05Z', content: { message: { content: 'All good.' } } } },
    })
    const waiting = () => host.querySelectorAll('button[aria-label="Play"][disabled]').length

    it('waits for its recording only when it is read aloud', () => {
        draw([spokenTo, answer('a')], { liveReplies: true })
        expect(waiting()).toBe(1)
        draw([spokenTo, answer('b')], { liveReplies: false })
        expect(waiting()).toBe(0)
        expect(host.textContent).toContain('All good.')
    })

    it('stays text when spoken replies are turned on after it', () => {
        draw([spokenTo, answer('a')], { liveReplies: false })
        draw([spokenTo, answer('a')], { liveReplies: true })
        expect(waiting()).toBe(0)
    })
})
