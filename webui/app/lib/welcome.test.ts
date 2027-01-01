import { describe, expect, it } from 'vitest'
import type { CurrentUser } from '../api/endpoints/auth'
import { welcomeFirst } from './welcome'

const user = (welcome?: boolean): CurrentUser => ({ user_id: 'u', username: 'danu', role_name: 'Member', permissions: [], welcome })
const at = (pathname: string, search = '', hash = '') => ({ pathname, search, hash })

describe('the first step of a new account', () => {
    it('comes before whatever page was asked for, and keeps its address', () => {
        expect(welcomeFirst(user(true), at('/milo/chat/t1', '?jump=3', '#end'))).toBe('/welcome?returnTo=%2Fmilo%2Fchat%2Ft1%3Fjump%3D3%23end')
    })
    it('comes back until it is answered, then never', () => {
        expect(welcomeFirst(user(true), at('/'))).not.toBeNull()
        expect(welcomeFirst(user(true), at('/settings/profile'))).not.toBeNull()
        expect(welcomeFirst(user(false), at('/'))).toBeNull()
    })
    it('is not asked of an older server, of nobody, or on itself', () => {
        expect(welcomeFirst(user(undefined), at('/'))).toBeNull()
        expect(welcomeFirst(null, at('/'))).toBeNull()
        expect(welcomeFirst(user(true), at('/welcome'))).toBeNull()
    })
})
