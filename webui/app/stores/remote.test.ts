import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import type { ClientHost } from '../api/frames'
import { registerClientTool } from '../lib/clientTools'
import { beginCall } from '../lib/clientTools/running'
import { useAgentAccess } from './agentAccess'
import { useConnection } from './connection'
import { forgetRemote, holdsSocket, isHosting, onRemoteEnded, remoteError, remoteFrame, remoteReconnected, useRemote } from './remote'

const shell = vi.hoisted(() => ({
    host: vi.fn(async () => ({ host_id: 'mac', name: 'MacBook' })),
    awake: vi.fn(async (on: boolean): Promise<{ held: boolean; reason?: string }> => ({ held: on })),
    hosting: vi.fn(async (_chats: number) => {}),
}))
vi.mock('../api/transport', async (original) => ({
    ...(await original<object>()),
    transport: { desktop: { remote: shell } },
}))

let offered: string[] = []
const setOn = (...kinds: string[]) => {
    offered = kinds
    // What is offered is asked again when a switch moves.
    useAgentAccess.setState({ browser: kinds.includes('web'), companion: kinds.includes('companion') })
}
const tool = (name: string, kind: string, remote: boolean) =>
    registerClientTool({
        definition: { name, category: kind, description: name, input_schema: { type: 'object' } } as never,
        handle: () => null,
        offered: () => offered.includes(kind),
        device: { label: kind, remote },
    })
tool('open', 'web', true)
tool('look', 'files', true)
tool('click', 'companion', false)

const frames: Record<string, any>[] = []
let connected = true
const send = vi.fn((_agent: string, _topic: string, frame: object) => {
    if (connected) frames.push((frame as { client_host: object }).client_host)
    return connected
})

let topic = ''
let tests = 0
const from = (host_id: string, state: ClientHost['state'], fresh_ms = 45_000) =>
    remoteFrame('oz', topic, { host_id, name: host_id, lends: ['web'], state, ...(state === 'connected' ? { fresh_ms } : {}) })
const { turnOn, turnOff } = useRemote.getState()
const flush = () => vi.advanceTimersByTimeAsync(0)

/** Turned on, and heard by the server. */
async function host() {
    const on = turnOn('oz', topic)
    await flush()
    from('mac', 'connected')
    expect(await on).toEqual({ ok: true })
    frames.length = 0
}

beforeEach(() => {
    vi.useFakeTimers()
    topic = `t${++tests}`
    connected = true
    frames.length = 0
    vi.clearAllMocks()
    setOn('web', 'companion')
    useConnection.setState({ send, state: { [`oz/${topic}`]: 'open' } })
})
afterEach(() => {
    forgetRemote('oz', topic)
    vi.useRealTimers()
})

describe('turning remote mode on', () => {
    it('lends only the tools marked for it, and keeps the computer awake', async () => {
        const on = turnOn('oz', topic)
        await flush()
        expect(frames).toHaveLength(1)
        expect(frames[0].on).toMatchObject({ host_id: 'mac', name: 'MacBook', lends: ['web'], replace: false })
        expect(frames[0].on.client_tools.map((t: { name: string }) => t.name)).toEqual(['open'])
        from('mac', 'connected')
        expect(await on).toEqual({ ok: true })
        expect(isHosting('oz', topic)).toBe(true)
        expect(shell.awake).toHaveBeenLastCalledWith(true)
        expect(shell.hosting).toHaveBeenLastCalledWith(1)
    })

    it('says who has the conversation, and replaces them only when told to', async () => {
        const on = turnOn('oz', topic)
        await flush()
        from('mini', 'connected')
        expect(remoteError('oz', topic, { code: 'host_taken', message: 'mini has it' })).toBe(true)
        expect(await on).toMatchObject({ ok: false, reason: 'taken' })
        expect(isHosting('oz', topic)).toBe(false)
        void turnOn('oz', topic, true)
        await flush()
        expect(frames.at(-1)!.on.replace).toBe(true)
    })

    it('gives up when nothing is offered, the socket is closed, or no answer comes', async () => {
        setOn('companion')
        expect(await turnOn('oz', topic)).toMatchObject({ reason: 'no_tools' })
        setOn('web')
        connected = false
        expect(await turnOn('oz', topic)).toMatchObject({ reason: 'offline' })
        connected = true
        const on = turnOn('oz', topic)
        await vi.advanceTimersByTimeAsync(10_000)
        expect(await on).toMatchObject({ reason: 'offline' })
        expect(frames.at(-1)).toEqual({ off: { host_id: 'mac' } })
        expect(holdsSocket('oz', topic)).toBe(false)
    })

    it('says why the system may sleep', async () => {
        shell.awake.mockResolvedValueOnce({ held: false, reason: 'no portal' })
        await host()
        expect(useRemote.getState().sleepReason).toBe('no portal')
    })
})

describe('while it is on', () => {
    it('beats every 15 seconds and turns on again after a reconnect', async () => {
        await host()
        await vi.advanceTimersByTimeAsync(30_000)
        expect(frames).toEqual([{ beat: { host_id: 'mac' } }, { beat: { host_id: 'mac' } }])
        useConnection.setState({ state: { [`oz/${topic}`]: 'offline' as never } })
        expect(useRemote.getState().hosted[`oz/${topic}`].state).toBe('reconnecting')
        // The server marked it offline when the socket went; that is not someone else taking over.
        from('mac', 'offline')
        remoteReconnected('oz', topic)
        expect(frames.at(-1)!.on).toMatchObject({ host_id: 'mac', replace: false })
        from('mac', 'connected')
        expect(useRemote.getState().hosted[`oz/${topic}`].state).toBe('on')
    })

    it('turns on again when the server lost the record', async () => {
        await host()
        expect(remoteError('oz', topic, { code: 'host_unknown', message: '' })).toBe(true)
        expect(frames.at(-1)!.on).toBeTruthy()
    })

    it('stops when another computer takes over, without ending that one', async () => {
        await host()
        const signal = beginCall(`oz/${topic}`, 'c1', true)
        const ended = vi.fn()
        const stop = onRemoteEnded(ended)
        from('mini', 'connected')
        stop()
        expect(isHosting('oz', topic)).toBe(false)
        expect(signal.aborted).toBe(true)
        expect(ended).toHaveBeenCalledWith('oz', topic)
        expect(frames).toEqual([])
        expect(shell.awake).toHaveBeenLastCalledWith(false)
    })

    it('follows the app’s switches, and ends when nothing is left to lend', async () => {
        await host()
        setOn('web', 'files')
        expect(frames.at(-1)!.on.lends).toEqual(['web', 'files'])
        setOn('files')
        expect(frames.at(-1)!.on.client_tools.map((t: { name: string }) => t.name)).toEqual(['look'])
        setOn('companion')
        expect(frames.at(-1)).toEqual({ off: { host_id: 'mac' } })
        expect(isHosting('oz', topic)).toBe(false)
    })
})

describe('turning it off', () => {
    it('refuses and cancels first, then waits for the server', async () => {
        await host()
        const lent = beginCall(`oz/${topic}`, 'c1', true)
        const own = beginCall(`oz/${topic}`, 'c2', false)
        const off = turnOff('oz', topic)
        expect(isHosting('oz', topic)).toBe(false)
        expect([lent.aborted, own.aborted]).toEqual([true, false])
        expect(frames).toEqual([{ off: { host_id: 'mac' } }])
        expect(holdsSocket('oz', topic)).toBe(true)
        from('mac', 'off')
        await off
        expect(holdsSocket('oz', topic)).toBe(false)
        expect(useRemote.getState().seen[`oz/${topic}`]).toBeUndefined()
    })

    it('waits a second at most', async () => {
        await host()
        let done = false
        void turnOff('oz', topic).then(() => (done = true))
        await vi.advanceTimersByTimeAsync(999)
        expect(done).toBe(false)
        await vi.advanceTimersByTimeAsync(1)
        expect(done).toBe(true)
    })

    it('clears what an earlier run of the app left behind', async () => {
        from('mac', 'offline')
        await flush()
        expect(frames).toEqual([{ off: { host_id: 'mac' } }])
    })
})

describe('what another device knows of the host', () => {
    const seen = () => useRemote.getState().seen[`oz/${topic}`]

    it('counts it as offline when nothing more is heard', async () => {
        from('mini', 'connected')
        await vi.advanceTimersByTimeAsync(40_000)
        from('mini', 'connected')
        await vi.advanceTimersByTimeAsync(44_000)
        expect(seen()).toMatchObject({ name: 'mini', connected: true })
        await vi.advanceTimersByTimeAsync(1_000)
        expect(seen()).toMatchObject({ name: 'mini', connected: false })
    })

    it('follows offline and off, and ignores the end of one already replaced', () => {
        from('mini', 'connected')
        from('mini', 'offline')
        expect(seen().connected).toBe(false)
        from('studio', 'connected')
        from('mini', 'off')
        expect(seen().name).toBe('studio')
        from('studio', 'off')
        expect(seen()).toBeUndefined()
    })
})
