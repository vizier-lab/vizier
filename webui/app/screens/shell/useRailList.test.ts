import { describe, expect, it } from 'vitest'
import { tile, type Entry } from '../../lib/rail/arrangement'
import { folderName, listEntries } from './useRailList'

const rows = (...ids: string[]) => new Map(ids.map((id) => [id, { id }]))

describe('listEntries', () => {
    it('keeps a folder and its order', () => {
        const stored: Entry[] = [{ type: 'folder', id: 'f1', tiles: ['b', 'a'] }, tile('c')]
        expect(listEntries(stored, rows('a', 'b', 'c'))).toEqual([
            { type: 'folder', id: 'f1', rows: [{ id: 'b' }, { id: 'a' }] },
            { type: 'row', row: { id: 'c' } },
        ])
    })

    it('drops what the person cannot see, and a folder left empty', () => {
        const stored: Entry[] = [{ type: 'folder', id: 'f1', tiles: ['a', 'gone'] }, { type: 'folder', id: 'f2', tiles: ['gone2'] }]
        expect(listEntries(stored, rows('a'))).toEqual([{ type: 'folder', id: 'f1', rows: [{ id: 'a' }] }])
    })

    it('puts a row nothing names last, and uses the given order with nothing saved', () => {
        expect(listEntries([tile('b')], rows('a', 'b')).map((e) => (e.type === 'row' ? e.row.id : e.id))).toEqual(['b', 'a'])
        expect(listEntries(undefined, rows('x', 'y')).map((e) => (e.type === 'row' ? e.row.id : e.id))).toEqual(['x', 'y'])
    })
})

describe('folderName', () => {
    it('names what a folder holds', () => {
        expect(folderName('agent', 1)).toBe('1 agent')
        expect(folderName('app', 3)).toBe('3 apps')
    })
})
