import { beforeEach, expect, it, vi } from 'vitest'
import type { AgentAccess } from '../api/transport'

const app = vi.hoisted(() => ({ get: vi.fn(), set: vi.fn(), onChange: vi.fn() }))
vi.mock('../api/transport', () => ({ isDesktop: true, transport: { desktop: { agentAccess: app } }, transportReady: Promise.resolve() }))

const on: AgentAccess = { browser: true, companion: true, level: 'borrow' }

/** A page that just loaded, in a window. */
async function fresh() {
    vi.resetModules()
    return import('./agentAccess')
}

beforeEach(() => {
    vi.clearAllMocks()
    vi.stubGlobal('window', {})
    app.get.mockResolvedValue(on)
    app.onChange.mockResolvedValue(() => {})
})

it('offers nothing before the app has answered', async () => {
    const { browserOn, companionOn, useAgentAccess } = await fresh()
    expect([browserOn(), companionOn(), useAgentAccess.getState().ready]).toEqual([false, false, false])
    useAgentAccess.getState().init()
    await vi.waitFor(() => expect(useAgentAccess.getState().ready).toBe(true))
    expect([browserOn(), companionOn()]).toEqual([true, true])
})

it('offers nothing when the app could not be asked', async () => {
    vi.spyOn(console, 'error').mockImplementation(() => {})
    app.get.mockRejectedValue(new Error('gone'))
    const { browserOn, useAgentAccess } = await fresh()
    useAgentAccess.getState().init()
    await vi.waitFor(() => expect(console.error).toHaveBeenCalled())
    expect(browserOn()).toBe(false)
})

it('follows a change made in the other window', async () => {
    const { browserOn, useAgentAccess } = await fresh()
    useAgentAccess.getState().init()
    await vi.waitFor(() => expect(useAgentAccess.getState().ready).toBe(true))
    app.onChange.mock.calls[0][0]({ ...on, browser: false })
    expect(browserOn()).toBe(false)
})

it('moves only once the app has answered, and not when it could not save', async () => {
    const { companionOn, useAgentAccess } = await fresh()
    await useAgentAccess.getState().refresh()
    let answer = (_: AgentAccess) => {}
    app.set.mockReturnValueOnce(new Promise<AgentAccess>((done) => (answer = done)))
    const changing = useAgentAccess.getState().change({ companion: false })
    expect(companionOn()).toBe(true)
    answer({ ...on, companion: false })
    await changing
    expect(companionOn()).toBe(false)

    app.set.mockRejectedValueOnce(new Error('disk full'))
    await expect(useAgentAccess.getState().change({ companion: true })).rejects.toThrow('disk full')
    expect(companionOn()).toBe(false)
})
