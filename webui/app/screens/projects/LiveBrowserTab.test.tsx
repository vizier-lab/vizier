// @vitest-environment happy-dom
import { act } from 'react'
import { createRoot, type Root } from 'react-dom/client'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'

const browser = vi.hoisted(() => ({
    share: vi.fn(async () => {}),
    status: vi.fn(async () => ({ open: false })),
    tab: vi.fn(async (_key: unknown, _change: unknown) => {}),
    input: vi.fn(async () => {}),
    handBack: vi.fn(async () => ({ page: null })),
    mute: vi.fn(async () => {}),
}))
vi.mock('../../api/transport', async (original) => ({ ...(await original<object>()), transport: { assetUrl: (p: string) => p, desktop: { browser } } }))
vi.mock('../../lib/browser/live', async (original) => ({ ...(await original<object>()), watchBrowser: () => () => {}, viewBrowser: () => {} }))

import { browserKey, useBrowserLive } from '../../lib/browser/live'
import { HANDED_BACK } from '../../lib/browser/handoff'
import { emptyTopic } from '../../lib/frames'
import { useProjects } from '../../stores/projects'
import { useTurns } from '../../stores/turns'
import { LiveBrowserTab } from './LiveBrowserTab'
import { WorkspaceContext } from './workspace'

const scope = { agentId: 'oz', projectId: 'p', topicId: 't' }
const key = { agentId: 'oz', topicId: 't' }
const list = [
    { tab: 't1', url: 'http://localhost:3000/', title: 'Shop' },
    { tab: 't2', url: 'http://localhost:3000/checkout', title: '' },
]
const live = (patch: object = {}) =>
    useBrowserLive.setState({
        browsers: { [browserKey(key)]: { state: 'idle', shared: true, shown: 't1', agent_tab: 't1', list, page: list[0], frame: { src: 'data:,', w: 100, h: 50 }, ...patch } },
    } as never)
const command = vi.fn()
const clientEvent = vi.fn()
const saveClientState = vi.fn()
const topic = (phase: string, call?: object) =>
    useTurns.setState({ command, clientEvent, saveClientState, topics: { 'oz/t': { ...emptyTopic(), phase, entries: call ? ENTRIES(call) : [] } } } as never)
const ENTRIES = (call: object) => [
    { uid: '1', timestamp: '2026-01-01T00:00:00Z', content: { Request: { content: { chat: 'hi' } } } },
    { uid: '2', timestamp: '2026-01-01T00:00:01Z', content: { ClientToolCall: call } },
]

let host: HTMLElement
let root: Root
beforeEach(() => {
    ;(globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true
    vi.clearAllMocks()
    host = document.body.appendChild(document.createElement('div'))
    root = createRoot(host)
    useBrowserLive.setState({ browsers: {} })
    useProjects.setState({ views: {}, pageWanted: {} })
    topic('idle')
})
afterEach(() => {
    act(() => root.unmount())
    host.remove()
})
const draw = () => act(async () => root.render(<WorkspaceContext.Provider value={{ scope, agentName: 'Oz' }}><LiveBrowserTab /></WorkspaceContext.Provider>))
const button = (name: string) => [...host.querySelectorAll('button')].find((b) => (b.getAttribute('aria-label') ?? b.textContent) === name)
const press = (name: string) => act(async () => button(name)!.click())
const page = () => host.querySelector('[role="application"]')

describe('the project browser', () => {
    it('is one window whose page is the person’s from the start', async () => {
        live()
        await draw()
        expect(host.querySelectorAll('[aria-label="Address"]')).toHaveLength(1)
        expect(page()).not.toBeNull()
        expect(host.textContent).not.toMatch(/Hand back|Take over/)
        expect([...host.querySelectorAll('[role="tab"]')].map((t) => t.textContent)).toEqual(['Shop', 'localhost:3000'])
    })

    it('brings the foot of the page out from under the message box, once the page is at its end', async () => {
        vi.spyOn(HTMLElement.prototype, 'offsetHeight', 'get').mockReturnValue(120)
        const turn = (deltaY: number) => act(async () => void page()!.dispatchEvent(new WheelEvent('wheel', { deltaY, bubbles: true, cancelable: true })))
        const lifted = () => (page()!.parentElement as HTMLElement).style.transform
        live({ end: false })
        await draw()
        await turn(50)
        expect([lifted(), browser.input.mock.calls.length]).toEqual(['', 1])
        await act(async () => live({ end: true }))
        await turn(500)
        expect([lifted(), browser.input.mock.calls.length]).toEqual(['translateY(-120px)', 1])
        await turn(-500)
        await turn(-50)
        expect([lifted(), browser.input.mock.calls.length]).toEqual(['', 2])
    })

    it('opens, switches and closes tabs', async () => {
        live()
        await draw()
        await press('New tab')
        await act(async () => host.querySelectorAll<HTMLElement>('[role="tab"]')[1].click())
        await press('Close Shop')
        expect(browser.tab.mock.calls.map(([, change]) => change)).toEqual([
            { action: 'open', url: 'about:blank', newTab: true },
            { action: 'switch', tab: 't2' },
            { action: 'close', tab: 't1' },
        ])
    })

    it('is the agent’s only in the tab it is at work in, until the person stops it', async () => {
        topic('running')
        live({ state: 'working' })
        await draw()
        expect(page()).toBeNull()
        await press('Stop')
        expect(command).toHaveBeenCalledWith('oz', 't', 'abort')
        await act(async () => live({ state: 'working', agent_tab: 't2' }))
        expect(page()).not.toBeNull()
    })

    it('brings back the page that was open, and says why one did not load', async () => {
        useProjects.getState().view(scope, { page: 'http://localhost:3000/a' })
        browser.tab.mockRejectedValueOnce('unreachable: it could not be loaded')
        await draw()
        expect(browser.tab).toHaveBeenCalledWith(key, { action: 'open', url: 'http://localhost:3000/a' })
        expect(host.textContent).toContain('it could not be loaded')
        await press('Try again')
        expect(browser.tab).toHaveBeenCalledTimes(2)
    })

    it('goes to the tab that already has a page asked for from elsewhere', async () => {
        live()
        await draw()
        await act(async () => useProjects.getState().openPage(scope, list[1].url))
        expect(browser.tab).toHaveBeenLastCalledWith(key, { action: 'switch', tab: 't2' })
        // A page of the project is loaded again: its file may have changed.
        const own = 'http://vizier-page.localhost/k/index.html'
        live({ list: [...list, { tab: 't3', url: own, title: 'Game' }] })
        await act(async () => useProjects.getState().openPage(scope, own))
        expect(browser.tab.mock.calls.slice(-2).map(([, to]) => to)).toEqual([{ action: 'switch', tab: 't3' }, { action: 'open', url: own }])
        live()
        await act(async () => useProjects.getState().openPage(scope, 'https://example.com/'))
        expect(browser.tab).toHaveBeenLastCalledWith(key, { action: 'open', url: 'https://example.com/', newTab: true })
    })

    it('asks for what only the person can do, on the page they already have', async () => {
        live({ state: 'waiting' })
        topic('idle', { name: 'browser_ask_person', category: 'browser', tool: 'ask_person', arguments: { need: 'sign_in', reason: 'To see orders' }, outcome: { status: 'ok', result: {} } })
        await draw()
        expect(host.textContent).toContain('Sign in to localhost:3000')
        expect(page()).not.toBeNull()
        await press('Done')
        expect(browser.handBack).toHaveBeenCalledWith(key)
        expect(saveClientState).toHaveBeenCalledWith('oz', 't', '2', expect.objectContaining({ handoff: 'handed_back' }))
        expect(clientEvent).toHaveBeenCalledWith('oz', 't', HANDED_BACK, {}, '2')
    })
})
