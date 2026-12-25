import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { hostWords, toolWords } from '../lib/remoteWords'
import { confirmEnding, endRemote, useEnding } from './ending'
import { useRemote } from './remote'

const turnOffAll = vi.fn(async () => {})
const hosted = (chats: number) =>
    Object.fromEntries(Array.from({ length: chats }, (_, i) => [`oz/${i}`, { state: 'on' as const, name: 'Mac', lends: ['Web browser'] }]))

beforeEach(() => useRemote.setState({ hosted: hosted(2), turnOffAll }))
afterEach(() => {
    vi.clearAllMocks()
    useEnding.getState().answer(false)
    useRemote.setState({ hosted: {} })
})

describe('ending remote mode', () => {
    it('asks nothing while no conversation uses this computer', async () => {
        useRemote.setState({ hosted: {} })
        expect(await endRemote({ kind: 'quit' })).toBe(true)
        expect(useEnding.getState().asking).toBeNull()
    })

    it('says what the other devices lose, and turns off once confirmed', async () => {
        const quitting = endRemote({ kind: 'quit' })
        expect(useEnding.getState().asking).toEqual({
            title: 'Quit Vizier?',
            message: 'Remote mode is on for 2 chats. Your other devices will no longer be able to use the web browser on this computer.',
            confirm: 'Quit',
        })
        expect(turnOffAll).not.toHaveBeenCalled()
        useEnding.getState().answer(true)
        expect(await quitting).toBe(true)
        expect(turnOffAll).toHaveBeenCalledOnce()
        expect(useEnding.getState().asking).toBeNull()
    })

    it('leaves it on when the person cancels', async () => {
        useRemote.setState({ hosted: hosted(1) })
        const switching = endRemote({ kind: 'switch', to: 'Olive' })
        expect(useEnding.getState().asking).toMatchObject({ title: 'Switch to Olive?', message: 'Remote mode is on for 1 chat. Switching account turns it off.' })
        useEnding.getState().answer(false)
        expect(await switching).toBe(false)
        expect(turnOffAll).not.toHaveBeenCalled()
    })

    it('answers an older question with no when a newer one is asked', async () => {
        const first = confirmEnding({ kind: 'sign_out' })
        const second = confirmEnding({ kind: 'quit' })
        expect(await first).toBe(false)
        expect(useEnding.getState().asking?.title).toBe('Quit Vizier?')
        useEnding.getState().answer(true)
        expect(await second).toBe(true)
    })
})

describe('the words for a lent computer', () => {
    it('names its tools', () => {
        expect(toolWords(['Web browser'])).toBe('web browser')
        expect(toolWords(['Web browser', 'Files', 'Terminal'])).toBe('web browser, files and terminal')
        expect(toolWords([])).toBe('tools')
        expect(hostWords({ name: 'MacBook Pro', lends: ['Web browser'], connected: true })).toBe('Using MacBook Pro’s web browser')
        expect(hostWords({ name: 'MacBook Pro', lends: ['Web browser'], connected: false })).toBe('MacBook Pro is offline. Its web browser can’t be used.')
    })
})
