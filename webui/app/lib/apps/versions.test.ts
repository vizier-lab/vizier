import { describe, expect, it } from 'vitest'
import { describeVersion } from './versions'

const now = Date.parse('2026-11-28T12:00:00Z')
const name = (id: string) => (id === 'archivist' ? 'Archivist' : id)
const version = (origin: string, verification: unknown) => ({ created_at: now - 120_000, origin, verification })

describe('describeVersion', () => {
    it('names the driver and the check', () => {
        expect(describeVersion(version('driver:archivist', { state: 'clean' }), name, now)).toEqual({
            text: '2m ago · Archivist · verified',
            problems: false,
        })
    })
    it('counts problems and flags them', () => {
        const line = describeVersion(version('driver:scout', { state: 'problems', problems: [{}, {}] }), name, now)
        expect(line).toEqual({ text: '2m ago · scout · 2 problems', problems: true })
    })
    it('says a version came from a chat page', () => {
        expect(describeVersion(version('page:pg_1', {}), name, now).text).toBe('2m ago · from a chat page')
    })
    it('says when a version was not checked', () => {
        expect(describeVersion(version('driver:archivist', { state: 'unverified', reason: 'no_tab' }), name, now).text).toBe(
            '2m ago · Archivist · unchecked'
        )
    })
})
