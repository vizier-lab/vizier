// @vitest-environment happy-dom
import { MotionGlobalConfig } from 'motion/react'
import { act } from 'react'
import { createRoot, type Root } from 'react-dom/client'
import { MemoryRouter } from 'react-router'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'

const api = vi.hoisted(() => ({ list: vi.fn(), pin: vi.fn() }))
vi.mock('../../api/endpoints/conversations', () => ({ listConversations: api.list, pinConversation: api.pin }))

import { ChannelConversations } from './ChannelConversations'

;(globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true
// Unmounting mid-animation cancels it, which happy-dom reports as an unhandled rejection.
MotionGlobalConfig.skipAnimations = true

const chat = (n: number, pinned = false) => ({
    channel: `discord__${n}`, kind: 'discord', title: `#room-${n}`, place: 'Lab', topics: 1,
    last_activity: '2026-12-20T10:00:00Z', latest_topic: 'DEFAULT', pinned,
})
const page = (items: unknown[], total: number, next: string | null = null) => ({
    items, total, next, counts: {}, places: [{ name: 'Lab', count: 30 }, { name: 'Acme', count: 10 }],
})

let root: Root
let host: HTMLElement
const names = () => [...host.querySelectorAll('li a')].map((a) => a.textContent?.match(/#room-\d+/)?.[0])

beforeEach(async () => {
    api.list.mockImplementation(async (_: string, query: { pinned?: boolean; cursor?: string }) =>
        query.pinned ? page([chat(2, true)], 1) : query.cursor ? page([chat(3)], 40) : page([chat(1), chat(2, true)], 40, 'more')
    )
    host = document.body.appendChild(document.createElement('div'))
    root = createRoot(host)
    await act(async () => root.render(<MemoryRouter><ChannelConversations agentId="a" kind="discord" /></MemoryRouter>))
})
afterEach(async () => {
    await act(async () => root.unmount())
    host.remove()
    vi.clearAllMocks()
})

describe('a channel’s conversations', () => {
    it('lists a pinned one once, at the top', () => {
        expect(names()).toEqual(['#room-2', '#room-1'])
    })

    it('fetches the next page only when asked', async () => {
        const more = [...host.querySelectorAll('button')].find((b) => b.textContent?.includes('Show more'))!
        expect(more.textContent).toContain('38')
        await act(async () => more.click())
        expect(names()).toEqual(['#room-2', '#room-1', '#room-3'])
        expect(api.list).toHaveBeenLastCalledWith('a', expect.objectContaining({ channel: 'discord', cursor: 'more' }))
    })

    it('narrows to one server, without the pinned group', async () => {
        await act(async () => host.querySelector<HTMLElement>('[aria-haspopup="listbox"]')!.click())
        const acme = [...document.querySelectorAll<HTMLElement>('[role="option"]')].find((o) => o.textContent?.includes('Acme'))!
        await act(async () => acme.click())
        expect(api.list).toHaveBeenLastCalledWith('a', expect.objectContaining({ place: 'Acme' }))
        expect(host.textContent).not.toContain('Pinned')
    })
})
