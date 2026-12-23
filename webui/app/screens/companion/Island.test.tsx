// @vitest-environment happy-dom
import { act } from 'react'
import { createRoot, type Root } from 'react-dom/client'
import { afterEach, beforeEach, expect, it, vi } from 'vitest'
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
const addons = vi.hoisted(() => ({ on: [] as string[] }))

vi.mock('../../api/transport', () => ({ isDesktop: true, transport: { authMode: 'desktop', desktop: { companion: shell } }, transportReady: Promise.resolve() }))
vi.mock('../../api/endpoints/timezone', () => ({ getInstanceZone: async () => 'UTC' }))
vi.mock('../../api/endpoints/integrations', () => ({
    integrationKinds: async () => [{ id: 'computer_use' }],
    listIntegrations: async (id: string) => ({ items: addons.on.includes(id) ? [{ kind: 'computer_use', enabled: true }] : [] }),
}))
vi.mock('./Talk', () => ({ Talk: ({ agent }: { agent: { name: string } }) => <p>Talking to {agent.name}</p> }))

let host: HTMLDivElement
let root: Root
const open = () => act(async () => root.render(<IslandPage />))
const names = () => [...host.querySelectorAll('[role="option"]')].map((el) => el.textContent)

beforeEach(() => {
    ;(globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true
    kept.clear()
    vi.stubGlobal('localStorage', { getItem: (k: string) => kept.get(k) ?? null, setItem: (k: string, v: string) => kept.set(k, v) })
    vi.clearAllMocks()
    addons.on = ['pele', 'linus']
    shell.wanted.mockResolvedValue({ agent_id: null, topic_id: null })
    shell.status.mockResolvedValue({ open: false })
    // As the shell does: an agent without the addon is refused.
    shell.begin.mockImplementation(async (id: string, topic: string) => {
        if (!addons.on.includes(id)) return false
        useCompanion.setState({ status: { open: true, agent_id: id, topic_id: topic } as never })
        return true
    })
    const agents = ['pele', 'linus', 'nora'].map((id) => ({ agent_id: id, name: id }))
    useAgents.setState({ agents, start: () => () => {}, refresh: async () => {} } as never)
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
    addons.on = ['linus']
    await open()
    expect(host.textContent).toBe('Talking to linus')
})

it('goes on with the conversation it was opened on', async () => {
    shell.wanted.mockResolvedValue({ agent_id: 'pele', topic_id: 'q4' })
    await open()
    expect(shell.begin).toHaveBeenCalledWith('pele', 'q4', 'pele')
})

it('asks when that conversation’s agent can’t see the screen', async () => {
    shell.wanted.mockResolvedValue({ agent_id: 'nora', topic_id: 'q4' })
    await open()
    expect(names()).toEqual(['pele', 'linus'])
})
