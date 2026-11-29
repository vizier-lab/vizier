import { describe, expect, it } from 'vitest'
import { appIdOf } from './draft'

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
