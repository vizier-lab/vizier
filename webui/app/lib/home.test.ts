import { describe, expect, it } from 'vitest'
import type { RecentConversation } from '../api/endpoints/overview'
import { faceOrder, faceState, greeting } from './home'

const talked = (...ids: string[]) => ids.map((agent_id) => ({ agent_id }) as RecentConversation)

describe('greeting and faces', () => {
    it('greets by the time of day', () => {
        expect(greeting('sam')).toMatch(/^Good (morning|afternoon|evening), sam\.$/)
    })
    it('says what needs the person before what the agent is doing', () => {
        expect(faceState(true, true, true)).toBe('failed')
        expect(faceState(false, true, true)).toBe('waiting')
        expect(faceState(false, false, true)).toBe('working')
        expect(faceState(false, false, false)).toBeUndefined()
    })
})

describe('faceOrder', () => {
    const ids = ['a', 'b', 'c', 'd']
    it('puts those talked to last first, once each, and drops the unknown', () => {
        expect(faceOrder(ids, talked('c', 'gone', 'b', 'c'), 4)).toEqual(['c', 'b', 'a', 'd'])
    })
    it('keeps the chosen one in sight', () => {
        expect(faceOrder(ids, [], 2, 'd')).toEqual(['a', 'd'])
        expect(faceOrder(ids, [], 2, 'b')).toEqual(['a', 'b'])
    })
})
