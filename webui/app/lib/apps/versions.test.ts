import { describe, expect, it } from 'vitest'
import { describeVersion } from './versions'

describe('describeVersion', () => {
    const saved = { version: 4, created_at: 0 }
    it('leads with what changed', () => {
        const { title, detail } = describeVersion({ ...saved, summary: 'Add a monthly total' }, 1000)
        expect(title).toBe('Add a monthly total')
        expect(detail.startsWith('v4 · ')).toBe(true)
    })
    it('is the number and the time without a line', () => {
        expect(describeVersion({ ...saved, summary: null }, 1000).title).toBe('Version 4')
    })
})
