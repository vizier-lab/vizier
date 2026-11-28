import { describe, expect, it } from 'vitest'
import { appIdOf, shouldDiscard } from './draft'

describe('appIdOf', () => {
    it('reads the app of an app path', () => {
        expect(appIdOf('/apps/ap_1')).toBe('ap_1')
        expect(appIdOf('/apps/ap_1/main')).toBe('ap_1')
    })
    it('is null elsewhere', () => {
        expect(appIdOf('/')).toBeNull()
        expect(appIdOf('/apps')).toBeNull()
        expect(appIdOf('/quill/chat')).toBeNull()
    })
})

describe('shouldDiscard', () => {
    const unused = { draft: true, sent: false }
    it('discards an unused draft that was left', () => {
        expect(shouldDiscard('ap_1', null, unused)).toBe(true)
        expect(shouldDiscard('ap_1', 'ap_2', unused)).toBe(true)
    })
    it('keeps it while still on it', () => {
        expect(shouldDiscard('ap_1', 'ap_1', unused)).toBe(false)
    })
    it('keeps a draft something was sent to, and any app with a version', () => {
        expect(shouldDiscard('ap_1', null, { draft: true, sent: true })).toBe(false)
        expect(shouldDiscard('ap_1', null, { draft: false, sent: false })).toBe(false)
    })
    it('does nothing without a previous app or knowledge of it', () => {
        expect(shouldDiscard(null, 'ap_1', unused)).toBe(false)
        expect(shouldDiscard('ap_1', null, undefined)).toBe(false)
    })
})
