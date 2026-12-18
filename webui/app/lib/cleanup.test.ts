import { describe, expect, it } from 'vitest'
import { draftOf, firstRun, isDirty, restarts, runsWereCleaned, settingsOf, validDays } from './cleanup'

describe('cleanup settings on the page', () => {
    it('takes a whole number of days from 1 to 3650', () => {
        expect(validDays('90')).toBe(90)
        for (const bad of ['0', '3651', '-1', '1.5', 'ten', '']) expect(validDays(bad)).toBeNull()
    })

    it('starts a cleanup that is off from a sensible period', () => {
        const draft = draftOf({ conversations: null, files: 7 })
        expect(draft.conversations).toEqual({ on: false, days: '90' })
        expect(settingsOf(draft)).toEqual({ conversations: null, files: 7 })
    })

    it('has nothing to save until a switch or a period changes', () => {
        const saved = { conversations: 90, files: null }
        const draft = draftOf(saved)
        expect(isDirty(draft, saved)).toBe(false)
        const longer = { ...draft, conversations: { on: true, days: '120' } }
        expect(isDirty(longer, saved)).toBe(true)
        expect(restarts(longer, saved, 'conversations')).toBe(true)
        expect(isDirty({ ...draft, files: { on: true, days: '30' } }, saved)).toBe(true)
    })

    it('refuses to save a period that is on and out of range', () => {
        expect(settingsOf({ conversations: { on: true, days: '0' }, files: { on: false, days: 'x' } })).toBeUndefined()
    })

    it('runs a cleanup first one period after it is turned on', () => {
        const now = new Date(2026, 11, 18)
        expect(firstRun(30, now).toDateString()).toBe(new Date(2027, 0, 17).toDateString())
    })
})

describe('the end of a task run list', () => {
    const now = new Date('2026-12-18T12:00:00Z')
    it('says older runs were cleaned up when the task outlives the period and its runs do not', () => {
        expect(runsWereCleaned('2026-01-01T00:00:00Z', '2026-11-01T00:00:00Z', 90, now)).toBe(true)
    })
    it('says nothing for a young task, a run past the period, or cleanup off', () => {
        expect(runsWereCleaned('2026-11-01T00:00:00Z', '2026-11-02T00:00:00Z', 90, now)).toBe(false)
        expect(runsWereCleaned('2026-01-01T00:00:00Z', '2026-02-01T00:00:00Z', 90, now)).toBe(false)
        expect(runsWereCleaned('2026-01-01T00:00:00Z', '2026-11-01T00:00:00Z', null, now)).toBe(false)
    })
})
