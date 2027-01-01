import { describe, expect, it } from 'vitest'
import { currentLabel, parseSidebar } from './sidebar'

const rows = (n: number, prefix = 'r') => Array.from({ length: n }, (_, i) => ({ id: `${prefix}${i}`, label: `Row ${i}` }))

describe('parseSidebar', () => {
    it('takes the sidebar away for null', () => {
        expect(parseSidebar(null)).toEqual({ sidebar: null, problems: [] })
    })
    it('changes nothing for what it cannot read, and says why', () => {
        for (const value of ['nav', 7, { rows: 'all' }, { filters: [{ id: 'f', label: 'F', type: 'html' }] }]) {
            const { sidebar, problems } = parseSidebar(value)
            expect(sidebar).toBeUndefined()
            expect(problems).toHaveLength(1)
        }
    })
    it('ignores fields it does not know, markup included', () => {
        const { sidebar, problems } = parseSidebar({ html: '<b>', rows: [{ id: 'a', label: 'A', href: 'https://x', style: 'x' }] })
        expect([sidebar, problems]).toEqual([{ rows: [{ id: 'a', label: 'A' }] }, []])
    })
    it('draws no icon for an unknown name, and one of fact or due', () => {
        const { sidebar } = parseSidebar({ rows: [{ id: 'a', label: 'A', icon: 'nope', fact: 'x', due: 2 }] })
        expect(sidebar?.rows).toEqual([{ id: 'a', label: 'A', due: 2 }])
    })
    it('holds 200 rows over rows and groups together', () => {
        const { sidebar, problems } = parseSidebar({ rows: rows(150), groups: [{ id: 'g', label: 'G', rows: rows(80, 'g') }] })
        expect([sidebar?.rows?.length, sidebar?.groups?.[0].rows.length]).toEqual([150, 50])
        expect(problems).toHaveLength(1)
    })
    it('holds the other limits and reports each', () => {
        const options = Array.from({ length: 101 }, (_, i) => ({ value: String(i), label: String(i) }))
        const filter = (id: string) => ({ id, label: id, type: 'switch', value: false })
        const { sidebar, problems } = parseSidebar({
            context: { id: 'c', label: 'C', value: '0', options },
            foot: rows(5, 'f'),
            filters: [filter('a'), filter('b'), filter('c')],
            groups: Array.from({ length: 21 }, (_, i) => ({ id: `g${i}`, label: 'G', rows: [] })),
            status: 'x'.repeat(61),
            rows: [{ id: 'i'.repeat(65), label: 'A' }],
        })
        expect([sidebar?.context?.options.length, sidebar?.foot?.length, sidebar?.filters?.length, sidebar?.groups?.length]).toEqual([100, 4, 2, 20])
        expect([sidebar?.status, sidebar?.rows]).toEqual([undefined, []])
        expect(problems.length).toBeGreaterThanOrEqual(5)
    })
    it('names the current row wherever it is', () => {
        const { sidebar } = parseSidebar({ groups: [{ id: 'g', label: 'G', rows: [{ id: 'x', label: 'Found' }] }], current: 'x' })
        expect(currentLabel(sidebar!)).toBe('Found')
    })
})
