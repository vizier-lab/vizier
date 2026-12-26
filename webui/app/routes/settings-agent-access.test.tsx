// @vitest-environment happy-dom
import { MotionGlobalConfig } from 'motion/react'
import { act } from 'react'
import { createRoot, type Root } from 'react-dom/client'
import { MemoryRouter } from 'react-router'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import type { AgentAccess, SavedBrowser } from '../api/transport'

const app = vi.hoisted(() => ({
    access: { get: vi.fn(), set: vi.fn(), onChange: vi.fn(), openSettings: vi.fn() },
    browser: { saved: vi.fn(), forgetSignins: vi.fn() },
}))
vi.mock('../api/transport', async (original) => ({
    ...(await original<object>()),
    isDesktop: true,
    transport: { authMode: 'desktop', desktop: { agentAccess: app.access, browser: app.browser } },
}))

import { useAccounts } from '../stores/accounts'
import { useAgentAccess } from '../stores/agentAccess'
import { useAgents } from '../stores/agents'
import SettingsAgentAccess, { usedWhen } from './settings-agent-access'

MotionGlobalConfig.skipAnimations = true

let kept: AgentAccess
let saved: SavedBrowser[]
let host: HTMLElement
let root: Root
beforeEach(() => {
    ;(globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true
    vi.clearAllMocks()
    kept = { browser: true, companion: true, level: 'borrow' }
    saved = []
    app.access.get.mockImplementation(async () => kept)
    app.access.set.mockImplementation(async (change: Partial<AgentAccess>) => (kept = { ...kept, ...change }))
    app.browser.saved.mockImplementation(async () => saved)
    app.browser.forgetSignins.mockImplementation(async (id: string) => {
        saved = saved.filter((s) => s.agent_id !== id)
    })
    useAgentAccess.setState({ ready: false, browser: false, companion: false, level: null })
    useAgents.setState({ agents: [{ agent_id: 'oz', name: 'Oz' }, { agent_id: 'ada', name: 'Ada' }] } as never)
    useAccounts.setState({ accounts: [{ id: 'local', kind: 'local', label: 'This computer' }], active: 'local' } as never)
    host = document.body.appendChild(document.createElement('div'))
    root = createRoot(host)
})
afterEach(() => {
    act(() => root.unmount())
    host.remove()
})

const open = () => act(async () => root.render(<MemoryRouter><SettingsAgentAccess /></MemoryRouter>))
const named = (name: string) => [...document.querySelectorAll<HTMLElement>('button, [role=switch], [role=radio], [role=tab]')].filter((b) => b.getAttribute('aria-label') === name || b.textContent === name)
const press = (name: string) => act(async () => named(name).at(-1)!.click())
const isOn = (name: string) => named(name)[0].getAttribute('aria-checked') === 'true'
const text = () => document.body.textContent ?? ''

describe('the switches', () => {
    it('move only once the app has answered', async () => {
        await open()
        expect([isOn('Let agents browse'), isOn('Let agents join you')]).toEqual([true, true])
        let answer = (_: AgentAccess) => {}
        app.access.set.mockReturnValueOnce(new Promise<AgentAccess>((done) => (answer = done)))
        named('Let agents browse')[0].focus()
        await press('Let agents browse')
        expect(app.access.set).toHaveBeenCalledWith({ browser: false })
        expect(document.activeElement).toBe(named('Let agents browse')[0])
        expect(isOn('Let agents browse')).toBe(true)
        await act(async () => answer({ ...kept, browser: false }))
        expect(isOn('Let agents browse')).toBe(false)
    })

    it('stay where they are when it could not be saved, and say why', async () => {
        await open()
        app.access.set.mockRejectedValueOnce('The settings could not be saved: disk full')
        await press('Let agents join you')
        expect(isOn('Let agents join you')).toBe(true)
        expect(text()).toContain('disk full')
        await press('Let agents join you')
        expect(text()).not.toContain('disk full')
    })

    it('follow a change made in the island', async () => {
        await open()
        await act(async () => useAgentAccess.setState({ companion: false }))
        expect(isOn('Let agents join you')).toBe(false)
    })
})

describe('how far Companion may go', () => {
    it('is chosen, explained, and gone while Companion is off', async () => {
        await open()
        expect(text()).toContain('They also take your mouse and keyboard')
        await press('Look and point')
        expect(app.access.set).toHaveBeenCalledWith({ level: 'point' })
        expect(text()).toContain('You do the clicking.')
        await press('Let agents join you')
        expect(text()).not.toContain('How far they may go')
    })

    it('says so while it is not known yet, and can be chosen then too', async () => {
        kept = { ...kept, level: null }
        await open()
        expect(text()).toContain('Not known yet')
        await press('Click and type')
        expect(app.access.set).toHaveBeenCalledWith({ level: 'click' })
        expect(text()).not.toContain('Not known yet')
    })

    it('names the server that keeps what they read', async () => {
        useAccounts.setState({ accounts: [{ id: 'work', kind: 'server', label: 'Work' }], active: 'work' } as never)
        await open()
        expect(text()).toContain('are saved with the conversation on Work.')
    })
})

describe('the saved browsers', () => {
    it('are not mentioned when there are none', async () => {
        await open()
        expect(text()).not.toContain('Saved browsers')
    })

    it('are listed while the browser is off, and forgotten one at a time after asking', async () => {
        kept = { ...kept, browser: false }
        saved = [{ agent_id: 'ada', last_used: Date.now() }, { agent_id: 'oz', last_used: Date.now() }]
        await open()
        expect(text()).toMatch(/Ada.*Used today.*Oz.*Used today/)
        await press('Forget Ada’s sign-ins')
        expect(app.browser.forgetSignins).not.toHaveBeenCalled()
        await press('Forget')
        expect(app.browser.forgetSignins.mock.calls).toEqual([['ada']])
        expect(named('Forget Ada’s sign-ins')).toHaveLength(0)
        expect(named('Forget Oz’s sign-ins')).toHaveLength(1)
    })

    it('stay when they could not be forgotten, and the question says why', async () => {
        saved = [{ agent_id: 'oz', last_used: Date.now() }]
        app.browser.forgetSignins.mockRejectedValueOnce('the sign-ins could not be removed: in use')
        await open()
        await press('Forget Oz’s sign-ins')
        await press('Forget')
        expect(text()).toContain('in use')
        expect(named('Forget Oz’s sign-ins')).toHaveLength(1)
    })

    it('say when they were used by the day', () => {
        const now = new Date(2026, 7, 12, 0, 30)
        const at = (...date: [number, number, number, number]) => usedWhen(new Date(...date).getTime(), now)
        expect(at(2026, 7, 12, 0)).toBe('Used today')
        expect(at(2026, 7, 11, 23)).toBe('Used yesterday')
        expect(at(2026, 7, 9, 12)).toBe('Used 3 days ago')
        expect(at(2026, 6, 1, 12)).toMatch(/^Used .*July/)
    })
})
