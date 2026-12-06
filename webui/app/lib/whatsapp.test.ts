import { describe, expect, it } from 'vitest'
import { answersText, draftOf, expiryText, hasAdvanced, isComplete, settingsOf } from './whatsapp'

describe('whatsapp settings', () => {
    it('saves numbers without punctuation and one entry per line or comma', () => {
        expect(settingsOf({ phone: '+62 812-3456-7890', allowed: '+62 811 111, *\n\n628222', groups: true })).toEqual({
            phone_number: '6281234567890',
            allowed_numbers: ['+62 811 111', '*', '628222'],
            groups: true,
        })
    })

    it('reads saved settings back into the form', () => {
        expect(draftOf({ phone_number: '628', allowed_numbers: ['1', '2'], groups: false })).toEqual({ phone: '628', allowed: '1\n2', groups: false })
        expect(draftOf()).toEqual({ phone: '', allowed: '', groups: false })
    })

    it('needs only the account number', () => {
        expect(isComplete({ phone: '628', allowed: ' ', groups: false })).toBe(true)
        expect(isComplete({ phone: ' ', allowed: '628', groups: false })).toBe(false)
    })

    it('shows the advanced settings when any is set', () => {
        expect(hasAdvanced({ phone: '628', allowed: ' \n', groups: false })).toBe(false)
        expect(hasAdvanced({ phone: '628', allowed: '628111', groups: false })).toBe(true)
        expect(hasAdvanced({ phone: '628', allowed: '', groups: true })).toBe(true)
    })

    it('says who is answered', () => {
        expect(answersText({ allowed_numbers: ['*'] })).toBe('Anyone who writes to this number')
        expect(answersText({ allowed_numbers: [] })).toBe('Anyone who writes to this number')
        expect(answersText({})).toBe('Anyone who writes to this number')
        expect(answersText({ allowed_numbers: ['+62 811', '628222'] })).toBe('+62811, +628222')
    })

    it('counts a code down', () => {
        const at = '2026-01-01T00:03:00Z'
        expect(expiryText(at, Date.parse('2026-01-01T00:00:19Z'))).toBe('Expires in 2:41')
        expect(expiryText(at, Date.parse('2026-01-01T00:04:00Z'))).toBe('Expired')
    })
})
