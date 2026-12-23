import { describe, expect, it } from 'vitest'
import type { SessionFileRecord } from '../../api/frames'
import { sessionFileOf } from './filePromotion'

const files = [{ id: 'f1', file_id: 'abc', filename: 'notes.md' }] as SessionFileRecord[]

describe('what a preview may promote', () => {
    it('is a file the conversation keeps', () => {
        expect(sessionFileOf(files, '/files/abc')).toBe(files[0])
    })
    it('is never an artifact, nor another conversation’s file', () => {
        expect(sessionFileOf(files, '/agents/oz/artifacts/abc/content')).toBeUndefined()
        expect(sessionFileOf(files, '/files/xyz')).toBeUndefined()
    })
})
