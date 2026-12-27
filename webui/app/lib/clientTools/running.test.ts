import { afterEach, describe, expect, it, vi } from 'vitest'
import type { TopicOptions } from '../../api/socket'

const opened: TopicOptions[] = []
vi.mock('../../api/socket', () => ({
    openTopic: (_: unknown, opts: TopicOptions) => {
        opened.push(opts)
        return { send: () => true, close: () => {}, retryNow: () => {} }
    },
}))

const { useConnection } = await import('../../stores/connection')
const { beginCall, cancelCalls, endCall } = await import('./running')

const handlers = { onFrame: () => {}, onOpen: () => {} }

afterEach(() => useConnection.getState().close('a', 't'))

describe('calls whose connection is gone', () => {
    it('are cancelled when the socket drops, but for deferrable ones', () => {
        useConnection.getState().open('a', 't', handlers)
        const socket = opened[opened.length - 1]
        socket.onState('open')
        const [press, pick, other] = [beginCall('a/t', '1', false), beginCall('a/t', '2', false, true), beginCall('a/u', '3', false)]
        expect(press.aborted).toBe(false)
        socket.onState('reconnecting')
        expect([press.aborted, pick.aborted, other.aborted]).toEqual([true, false, false])
        endCall('a/t', '1')
        endCall('a/t', '2')
        endCall('a/u', '3')
    })

    it('are cancelled when the conversation is closed', () => {
        useConnection.getState().open('a', 't', handlers)
        const press = beginCall('a/t', '1', false)
        useConnection.getState().close('a', 't')
        expect(press.aborted).toBe(true)
        endCall('a/t', '1')
    })

    it('does nothing for a conversation without calls', () => {
        expect(() => cancelCalls('nobody/here')).not.toThrow()
    })
})
