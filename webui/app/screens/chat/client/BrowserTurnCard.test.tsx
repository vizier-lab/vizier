// @vitest-environment happy-dom
import { act } from 'react'
import { createRoot, type Root } from 'react-dom/client'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'

const shell = vi.hoisted(() => ({ browser: undefined as any }))
vi.mock('../../../api/transport', async (original) => ({
    ...(await original<object>()),
    transport: { assetUrl: (p: string) => p, get desktop() { return shell.browser && { browser: shell.browser } } },
}))
vi.mock('../../../lib/browser/live', async (original) => ({ ...(await original<object>()), watchBrowser: () => () => {}, viewBrowser: () => {} }))

import { browserKey, useBrowserLive } from '../../../lib/browser/live'
import { DECLINED } from '../../../lib/browser/handoff'
import { useRemote } from '../../../stores/remote'
import { BrowserTurnCard } from './BrowserTurnCard'

const saveState = vi.fn()
const sendEvent = vi.fn()
const group = (handoff: string) =>
    ({
        calls: [
            { callId: '1', tool: 'open', args: {}, outcome: { status: 'ok', result: { page: { url: 'https://flights.example.com/login', title: 'Flights' } } } },
            { callId: '2', tool: 'ask_person', args: { need: 'sign_in', reason: 'To see fares' }, state: { handoff }, outcome: { status: 'ok', result: {} } },
        ],
        latest: true,
        running: false,
        contextFor: () => ({ saveState, sendEvent }),
    }) as never

let host: HTMLElement
let root: Root
beforeEach(() => {
    ;(globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true
    host = document.body.appendChild(document.createElement('div'))
    root = createRoot(host)
    shell.browser = undefined
    vi.clearAllMocks()
    useBrowserLive.setState({ browsers: {} })
    useRemote.setState({ me: null, seen: { 'oz/t': { host_id: 'mac', name: 'MacBook Pro', lends: ['Web browser'], connected: true } } })
})
afterEach(() => {
    act(() => root.unmount())
    host.remove()
})
const draw = (handoff = 'waiting') => act(async () => root.render(<BrowserTurnCard agentId="oz" topicId="t" group={group(handoff)} />))
const labels = () => [...host.querySelectorAll('button')].map((b) => b.getAttribute('aria-label') ?? b.textContent)
const live = (state: string) => useBrowserLive.setState({ browsers: { [browserKey({ agentId: 'oz', topicId: 't' })]: { state } } } as never)

describe('a request for the person, on a device without the browser', () => {
    it('says which computer it needs, and offers only to skip it', async () => {
        await draw()
        expect(host.textContent).toContain('Sign in to flights.example.com')
        expect(host.textContent).toContain('You can only do this on MacBook Pro.')
        expect(labels()).toEqual(['Skip this step'])
        await act(async () => host.querySelector('button')!.click())
        expect(saveState).toHaveBeenCalledWith(expect.objectContaining({ handoff: 'declined' }))
        expect(sendEvent).toHaveBeenCalledWith(DECLINED, {})
    })

    it('is the page list again once answered', async () => {
        await draw('declined')
        expect(host.textContent).not.toContain('You can only do this')
    })

    it('is drawn the same in another desktop app, which leaves the request alone', async () => {
        shell.browser = { handBack: vi.fn() }
        useRemote.setState({ me: { host_id: 'mini', name: 'Mac mini' } })
        live('closed')
        await draw()
        expect(host.textContent).toContain('You can only do this on MacBook Pro.')
        expect(saveState).not.toHaveBeenCalled()
        await act(async () => host.querySelector('button')!.click())
        expect(shell.browser.handBack).not.toHaveBeenCalled()
        expect(sendEvent).toHaveBeenCalledOnce()
    })
})

describe('on the computer with the browser', () => {
    it('gives the browser back when the request was skipped on another device', async () => {
        shell.browser = { handBack: vi.fn(async () => ({ page: null })) }
        useRemote.setState({ me: { host_id: 'mac', name: 'MacBook Pro' } })
        live('waiting')
        await draw()
        expect(labels()).toContain('Take over')
        expect(shell.browser.handBack).not.toHaveBeenCalled()
        await draw('declined')
        expect(shell.browser.handBack).toHaveBeenCalledOnce()
        expect(sendEvent).not.toHaveBeenCalled()
    })
})
