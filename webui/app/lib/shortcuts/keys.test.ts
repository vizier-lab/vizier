import { describe, expect, it } from 'vitest'
import { comboOf, heldOf, refusal, showKeys } from './keys'

type Press = Parameters<typeof comboOf>[0]
const press = (key: string, code: string, held: Partial<Press> = {}): Press => ({ key, code, ctrlKey: false, metaKey: false, altKey: false, shiftKey: false, ...held })

describe('reading keys', () => {
    it('writes the same string for Ctrl and for ⌘ on a Mac', () => {
        expect(comboOf(press('O', 'KeyO', { ctrlKey: true, shiftKey: true }), false)).toBe('mod+shift+o')
        expect(comboOf(press('o', 'KeyO', { metaKey: true, shiftKey: true }), true)).toBe('mod+shift+o')
        expect(comboOf(press('o', 'KeyO', { ctrlKey: true }), true)).toBe('ctrl+o')
    })

    it('goes by the character typed, so it follows the layout', () => {
        expect(comboOf(press('a', 'KeyQ', { ctrlKey: true }), false)).toBe('mod+a')
    })

    it('goes by the key where a modifier or an alphabet types something else', () => {
        expect(comboOf(press('!', 'Digit1', { ctrlKey: true, shiftKey: true }), false)).toBe('mod+shift+1')
        expect(comboOf(press('ø', 'KeyO', { altKey: true }), true)).toBe('alt+o')
        expect(comboOf(press('л', 'KeyK', { ctrlKey: true }), false)).toBe('mod+k')
    })

    it('waits while only modifiers are held', () => {
        const held = press('Shift', 'ShiftLeft', { ctrlKey: true, shiftKey: true })
        expect(comboOf(held, false)).toBeNull()
        expect(heldOf(held, false)).toBe('mod+shift')
    })

    it('takes AltGr for typing, though Windows calls it Ctrl and Alt', () => {
        const at = { ...press('@', 'KeyQ', { ctrlKey: true, altKey: true }), getModifierState: (k: string) => k === 'AltGraph' }
        expect(comboOf(at, false)).toBe('@')
    })

    it('keeps the plus key apart from what joins the keys', () => {
        expect(showKeys(comboOf(press('+', 'Equal', { ctrlKey: true }), false)!, false)).toBe('Ctrl +')
    })
})

it('shows keys the way each system writes them', () => {
    expect(showKeys('mod+alt+shift+o', false)).toBe('Ctrl Alt Shift O')
    expect(showKeys('mod+alt+shift+o', true)).toBe('⌥⇧⌘O')
    expect(showKeys('alt+arrowup', false)).toBe('Alt ↑')
    expect(showKeys('mod+shift', false)).toBe('Ctrl Shift')
})

it('refuses what typing and editing need', () => {
    expect(refusal('p', false)).toBe('P is used for typing. Add Ctrl or Alt.')
    expect(refusal('shift+p', true)).toContain('Add ⌘, ⌥ or ⌃')
    expect(refusal('mod+c', false)).toBe('Ctrl C is Copy. Choose other keys.')
    expect(refusal('mod+shift+c', false)).toBeNull()
    expect(refusal('f5', false)).toBeNull()
})
