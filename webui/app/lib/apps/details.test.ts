import { describe, expect, it } from 'vitest'
import { iconChoices, removalMessage, renamePatch } from './details'

describe('iconChoices', () => {
    it('offers the set, with the app’s own icon chosen', () => {
        const { icons, value } = iconChoices('wallet')
        expect(value).toBe('wallet')
        expect(icons).toContain('wallet')
        // The "no icon" cell makes two rows of nine.
        expect(icons).toHaveLength(17)
    })
    it('puts an icon from outside the set first', () => {
        const { icons, value } = iconChoices('mail')
        expect([icons[0], value, icons.length]).toEqual(['mail', 'mail', 17])
    })
    it('reads no icon, or a name nothing draws, as none', () => {
        for (const icon of [null, undefined, '', 'heart']) expect(iconChoices(icon).value).toBeNull()
    })
})

describe('renamePatch', () => {
    const app = { name: 'Habits', icon: 'wallet' }
    it('sends only what changed, with the name trimmed', () => {
        expect(renamePatch(app, ' Routines ', 'wallet')).toEqual({ name: 'Routines' })
        expect(renamePatch(app, 'Habits', 'book')).toEqual({ icon: 'book' })
        expect(renamePatch(app, 'Habits', null)).toEqual({ icon: '' })
    })
    it('is nothing when nothing changed', () => {
        expect(renamePatch(app, 'Habits ', 'wallet')).toBeNull()
    })
    it('leaves an icon nothing draws alone until another is chosen', () => {
        const odd = { name: 'Habits', icon: 'heart' }
        expect(renamePatch(odd, 'Habits', null)).toBeNull()
        expect(renamePatch(odd, 'Habits', 'book')).toEqual({ icon: 'book' })
    })
})

describe('removalMessage', () => {
    it('names what is lost', () => {
        expect(removalMessage({ latest_version: 4 })).toBe(
            'This deletes its 4 versions, data, files, schedules and approvals, and can’t be undone. Its conversations stay with their agents.'
        )
        expect(removalMessage({ latest_version: 1 })).toContain('its version, data')
    })
    it('has little to name for a draft', () => {
        expect(removalMessage({ latest_version: 0 })).toBe('This deletes the draft and can’t be undone. Its conversations stay with their agents.')
    })
})
