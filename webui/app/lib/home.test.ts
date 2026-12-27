import { describe, expect, it } from 'vitest'
import type { RecentConversation } from '../api/endpoints/overview'
import { faceOrder, headline } from './home'

const talked = (...ids: string[]) => ids.map((agent_id) => ({ agent_id }) as RecentConversation)

describe('headline', () => {
    it('counts what waits, and greets when nothing does', () => {
        expect(headline(0, 'sam')).toMatch(/^Good (morning|afternoon|evening), sam\.$/)
        expect(headline(1)).toBe('One thing needs you.')
        expect(headline(2)).toBe('Two things need you.')
        expect(headline(10)).toBe('Ten or more things need you.')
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
