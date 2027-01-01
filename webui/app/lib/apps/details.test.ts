import { describe, expect, it } from 'vitest'
import { removalMessage, renamePatch } from './details'

describe('renamePatch', () => {
    const app = { name: 'Habits', icon: 'wallet', picture: null }
    const icon = (name: string | null) => ({ icon: name, picture: null })
    it('sends only what changed, with the name trimmed', () => {
        expect(renamePatch(app, ' Routines ', icon('wallet'))).toEqual({ name: 'Routines' })
        expect(renamePatch(app, 'Habits', icon('book'))).toEqual({ icon: 'book' })
        expect(renamePatch(app, 'Habits', icon(null))).toEqual({ icon: '' })
    })
    it('is nothing when nothing changed', () => {
        expect(renamePatch(app, 'Habits ', icon('wallet'))).toBeNull()
    })
    it('leaves an icon nothing draws alone until another is chosen', () => {
        const odd = { name: 'Habits', icon: 'no-such-icon' }
        expect(renamePatch(odd, 'Habits', icon(null))).toBeNull()
        expect(renamePatch(odd, 'Habits', icon('book'))).toEqual({ icon: 'book' })
    })
    it('sends a new picture as its bytes, and drops one for an icon or the letter', () => {
        const url = 'data:image/png;base64,AAAA'
        expect(renamePatch(app, 'Habits', { icon: null, picture: url })).toEqual({ picture: 'AAAA' })
        const pictured = { name: 'Habits', icon: null, picture: url }
        expect(renamePatch(pictured, 'Habits', { icon: null, picture: url })).toBeNull()
        expect(renamePatch(pictured, 'Habits', icon(null))).toEqual({ icon: '' })
        expect(renamePatch(pictured, 'Habits', icon('book'))).toEqual({ icon: 'book' })
    })
})

describe('removalMessage', () => {
    it('names what is lost', () => {
        expect(removalMessage({ latest_version: 4 })).toBe(
            'This deletes its 4 versions, data and files, and can’t be undone. Its conversations stay with their agents.'
        )
        expect(removalMessage({ latest_version: 1 })).toContain('its version, data')
    })
    it('has little to name for a draft', () => {
        expect(removalMessage({ latest_version: 0 })).toBe('This deletes the draft and can’t be undone. Its conversations stay with their agents.')
    })
})
