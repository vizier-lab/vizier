import { beforeEach, describe, expect, it, vi } from 'vitest'
import type { Person } from '../api/endpoints/people'

vi.mock('../api/endpoints/people', async (original) => ({ ...(await original<object>()), getPeople: vi.fn() }))

import { getPeople } from '../api/endpoints/people'
import { useNotifications } from './notifications'
import { usePeople } from './people'
import { useSession } from './session'

const ask = vi.mocked(getPeople)
const person = (user_id: string, name = user_id): Person => ({ user_id, username: user_id, name })
const settled = () => new Promise((done) => setTimeout(done, 5))

beforeEach(() => {
    usePeople.getState().reset()
    ask.mockReset()
    ask.mockImplementation(async (ids) => ids.filter((id) => id !== 'gone').map((id) => person(id)))
    useSession.setState({ user: null })
})

describe('people', () => {
    it('asks once for everyone a screen wants, and keeps the answer', async () => {
        for (const id of ['a', 'b', 'a', 'gone']) usePeople.getState().want(id)
        await settled()
        expect(ask.mock.calls).toEqual([[['a', 'b', 'gone']]])
        expect(usePeople.getState().known).toMatchObject({ a: { name: 'a' }, gone: null })
        usePeople.getState().want('a')
        await settled()
        expect(ask).toHaveBeenCalledTimes(1)
    })

    it('splits a long list into requests of a hundred', async () => {
        for (let i = 0; i < 250; i++) usePeople.getState().want(`p${i}`)
        await settled()
        expect(ask.mock.calls.map(([ids]) => ids.length)).toEqual([100, 100, 50])
    })

    it('reads someone again when they change, only if they are shown', async () => {
        usePeople.getState().want('a')
        await settled()
        ask.mockResolvedValue([person('a', 'Anna')])
        useNotifications.getState().receive({ type: 'person_changed', user_id: 'a' })
        useNotifications.getState().receive({ type: 'person_changed', user_id: 'stranger' })
        await settled()
        expect(ask.mock.calls.slice(1)).toEqual([[['a']]])
        expect(usePeople.getState().known.a?.name).toBe('Anna')
    })

    it('reads everyone held again after a gap in the stream', async () => {
        usePeople.getState().want('a')
        usePeople.getState().want('b')
        await settled()
        usePeople.getState().refreshAll()
        await settled()
        expect(ask.mock.calls[1]).toEqual([['a', 'b']])
    })

    it('drops an older answer that arrives late, and asks again after a failure', async () => {
        let late!: (people: Person[]) => void
        ask.mockReturnValueOnce(new Promise((done) => (late = done)))
        usePeople.getState().want('a')
        await settled()
        ask.mockResolvedValueOnce([person('a', 'New')])
        usePeople.getState().changed('a')
        await settled()
        late([person('a', 'Old')])
        await settled()
        expect(usePeople.getState().known.a?.name).toBe('New')

        ask.mockRejectedValueOnce(new Error('offline'))
        usePeople.getState().want('b')
        await settled()
        usePeople.getState().want('b')
        await settled()
        expect(usePeople.getState().known.b?.name).toBe('b')
    })

    it('follows a change to oneself made on another device, and forgets everyone with the session', async () => {
        useSession.setState({ user: { user_id: 'me', username: 'me', role_name: 'Member', permissions: [] } })
        ask.mockResolvedValue([person('me', 'Danu')])
        usePeople.getState().want('me')
        await settled()
        expect(useSession.getState().user?.name).toBe('Danu')
        useSession.setState({ user: null })
        expect(usePeople.getState().known).toEqual({})
    })
})
