// @vitest-environment happy-dom
import { act } from 'react'
import { createRoot, type Root } from 'react-dom/client'
import { afterEach, beforeEach, expect, it, vi } from 'vitest'
import { useAgentAccess } from '../../stores/agentAccess'
import { useAgents } from '../../stores/agents'
import { useCompanion } from '../../stores/companion'
import { useSession } from '../../stores/session'
import { IslandPage } from './Island'

const shell = vi.hoisted(() => ({
    wanted: vi.fn(),
    status: vi.fn(),
    begin: vi.fn(),
    end: vi.fn(),
    size: vi.fn(async () => {}),
    onOpen: vi.fn(async () => () => {}),
}))
const kept = new Map<string, string>()
const app = vi.hoisted(() => ({ get: vi.fn(), set: vi.fn(), openSettings: vi.fn() }))

vi.mock('../../api/transport', () => ({ isDesktop: true, transport: { authMode: 'desktop', desktop: { companion: shell, agentAccess: app } }, transportReady: Promise.resolve() }))
vi.mock('../../api/endpoints/timezone', () => ({ getInstanceZone: async () => 'UTC' }))
vi.mock('./Talk', () => ({ Talk: ({ agent }: { agent: { name: string } }) => <p>Talking to {agent.name}</p> }))

let host: HTMLDivElement
let root: Root
const open = () => act(async () => root.render(<IslandPage />))
const has = (...ids: string[]) =>
    useAgents.setState({
        agents: ids.map((id) => ({ agent_id: id, name: id, access: { level: 'chat', actions: id === 'nora' ? [] : ['chat'] } })),
        start: () => () => {},
        refresh: async () => {},
    } as never)
const button = (name: string) => [...host.querySelectorAll('button')].find((b) => b.textContent === name || b.getAttribute('aria-label') === name)!
const names = () => [...host.querySelectorAll('[role="option"]')].map((el) => el.textContent)

beforeEach(() => {
    ;(globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true
    kept.clear()
    vi.stubGlobal('localStorage', { getItem: (k: string) => kept.get(k) ?? null, setItem: (k: string, v: string) => kept.set(k, v) })
    vi.clearAllMocks()
    useAgentAccess.setState({ ready: true, browser: true, companion: true, level: 'borrow' })
    app.set.mockImplementation(async (change: object) => ({ browser: true, companion: true, level: 'borrow', ...change }))
    shell.wanted.mockResolvedValue({ agent_id: null, topic_id: null })
    shell.status.mockResolvedValue({ open: false })
    // As the shell does: nothing begins while Companion is off.
    shell.begin.mockImplementation(async (id: string, topic: string) => {
        if (!useAgentAccess.getState().companion) return false
        useCompanion.setState({ status: { open: true, agent_id: id, topic_id: topic } as never })
        return true
    })
    // Nora is one the person may see but not chat with.
    has('pele', 'linus', 'nora')
    useSession.setState({ user: { user_id: 'ana' } as never })
    useCompanion.setState({ status: null })
    host = document.body.appendChild(document.createElement('div'))
    root = createRoot(host)
})
afterEach(() => {
    act(() => root.unmount())
    host.remove()
    vi.unstubAllGlobals()
})

it('asks which agent when it was opened without a conversation, the last one first', async () => {
    kept.set('vizier.companion.agent', 'linus')
    await open()
    expect(shell.begin).not.toHaveBeenCalled()
    expect(names()).toEqual(['linus', 'pele'])
    expect(document.activeElement).toBe(host.querySelector('input'))

    await act(async () => (host.querySelectorAll('[role="option"]')[1] as HTMLElement).click())
    expect(shell.begin).toHaveBeenCalledWith('pele', expect.any(String), 'pele')
    expect(host.textContent).toBe('Talking to pele')
})

it('closes on Escape without starting anything', async () => {
    await open()
    act(() => void window.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape' })))
    expect(shell.end).toHaveBeenCalled()
    expect(shell.begin).not.toHaveBeenCalled()
})

it('starts at once when only one agent can', async () => {
    has('linus', 'nora')
    await open()
    expect(host.textContent).toBe('Talking to linus')
})

it('goes on with the conversation it was opened on', async () => {
    shell.wanted.mockResolvedValue({ agent_id: 'pele', topic_id: 'q4' })
    await open()
    expect(shell.begin).toHaveBeenCalledWith('pele', 'q4', 'pele')
})

it('asks when the person may not chat with that conversation’s agent', async () => {
    shell.wanted.mockResolvedValue({ agent_id: 'nora', topic_id: 'q4' })
    await open()
    expect(names()).toEqual(['pele', 'linus'])
})

it('says that there is no agent to chat with', async () => {
    has('nora')
    await open()
    expect(host.textContent).toContain('No agent to chat with yet')
})

it('says that the server didn’t answer, and doesn’t pretend to open', async () => {
    vi.spyOn(console, 'error').mockImplementation(() => {})
    shell.wanted.mockRejectedValueOnce(new Error('offline'))
    await open()
    expect(host.textContent).toContain('Vizier didn’t answer')
})

it('says that Companion is off, and goes on with the conversation once it is turned on', async () => {
    useAgentAccess.setState({ companion: false })
    // The shell says only once what it was opened for.
    shell.wanted.mockResolvedValueOnce({ agent_id: 'pele', topic_id: 'q4' }).mockResolvedValue(null)
    await open()
    expect(host.textContent).toContain('Companion is off')
    expect(shell.begin).not.toHaveBeenCalled()

    await act(async () => button('Turn on').click())
    expect(app.set).toHaveBeenCalledWith({ companion: true })
    expect(shell.begin).toHaveBeenCalledWith('pele', 'q4', 'pele')
    expect(host.textContent).toBe('Talking to pele')
})

it('stays off when it is closed, or when it could not be turned on', async () => {
    useAgentAccess.setState({ companion: false })
    app.set.mockRejectedValueOnce(new Error('The disk is full'))
    await open()
    await act(async () => button('Turn on').click())
    expect(host.textContent).toContain('The disk is full')
    expect(useAgentAccess.getState().companion).toBe(false)

    act(() => void window.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape' })))
    expect(shell.end).toHaveBeenCalled()
    expect(app.set).toHaveBeenCalledTimes(1)
})

it('leads to the settings page', async () => {
    useAgentAccess.setState({ companion: false })
    await open()
    await act(async () => button('Agent access settings').click())
    expect(app.openSettings).toHaveBeenCalled()
})
