import { readFileSync } from 'node:fs'
import { describe, expect, it } from 'vitest'
import type { ExportPart, ExportSummary } from '../api/endpoints/agentFile'
import { exportFile, goneNames, itemsOf, keepExisting, pick, pickPart, selectionOf, sharedNames, startingChoice, timingOf } from './exportChoice'

const item = (id: string, rest = {}) => ({ id, name: id.toUpperCase(), enabled: true, ...rest })
const summary: ExportSummary = {
    parts: { memories: { count: 2, bytes: 1000 }, journal: { count: 1, bytes: 100 }, artifacts: { count: 1, bytes: 9000 }, history: { count: 3, bytes: 500 } },
    secrets: 1,
    history_allowed: true,
    other_authors: 0,
    definition_bytes: 50,
    integration_items: [item('d', { family: 'channel', kind: 'discord' }), item('b', { family: 'addon', kind: 'brave_search' }), item('g', { family: 'mcp', kind: 'mcp' })],
    schedule_items: [item('s1'), item('s2'), item('s3')],
    trigger_items: [item('t1')],
}

describe('an export’s choice', () => {
    it('starts with all connections and their settings, and without history, schedules or triggers', () => {
        expect(startingChoice(summary)).toEqual({ parts: ['memories', 'journal', 'artifacts'], settings: true, integrations: ['d', 'b', 'g'], schedules: [], triggers: [] })
    })

    it('includes and leaves out some without touching the others', () => {
        const start = pick(startingChoice(summary), 'schedules', ['s2'], true)
        const more = pick(start, 'schedules', ['s1', 's2'], true)
        expect([...more.schedules].sort()).toEqual(['s1', 's2'])
        expect(pick(more, 'schedules', ['s1'], false).schedules).toEqual(['s2'])
        expect(pick(more, 'mcp', ['g'], false).integrations).toEqual(['d', 'b'])
        expect(more.triggers).toEqual([])
        expect(pickPart(start, 'history', true).parts).toContain('history')
    })

    it('drops what is gone and never adds what is new', () => {
        const chosen = pick(startingChoice(summary), 'schedules', ['s1', 's3'], true)
        const later = { ...summary, integration_items: [...summary.integration_items.slice(1), item('new', { family: 'addon' })], schedule_items: [item('s3'), item('s4')] }
        const kept = keepExisting(chosen, later)
        expect(kept.integrations).toEqual(['b', 'g'])
        expect(kept.schedules).toEqual(['s3'])
        expect(goneNames([{ what: 'integration', id: 'd' }, { what: 'schedule', id: 'unknown' }], summary)).toEqual(['D', 'unknown'])
    })

    it('groups connections by family', () => {
        expect(itemsOf(summary, 'mcp').map((i) => i.id)).toEqual(['g'])
        expect(itemsOf(summary, 'triggers').map((i) => i.id)).toEqual(['t1'])
    })

    it('asks for settings only with a connection', () => {
        expect(selectionOf({ ...startingChoice(summary), integrations: [] }).settings).toBe(false)
    })

    it('adds up what is chosen, and names a Vizierfile after the agent', () => {
        const start = startingChoice(summary)
        expect(exportFile('aria', 'Aria', start, summary)).toEqual({ name: 'aria.vz', bytes: 10150 })
        expect(exportFile('aria', 'Aria B!', { ...start, parts: [], settings: false }, summary)).toEqual({ name: 'Aria-B.Vizierfile', bytes: 50 })
    })

    // The same table the engine names its files by.
    const table = JSON.parse(readFileSync(new URL('../../../crates/vizier-core/tests/fixtures/agent_file/file-type.json', import.meta.url), 'utf8')) as {
        parts: ExportPart[]
        settings: boolean | null
        connections: number
        archive: boolean
    }[]
    for (const row of table.filter((r) => r.settings !== null))
        it(`saves a ${row.archive ? '.vz' : 'Vizierfile'} with ${row.parts.length} parts, settings ${row.settings} and ${row.connections} connections`, () => {
            const choice = { ...startingChoice(summary), parts: row.parts, settings: row.settings!, integrations: ['d', 'b'].slice(0, row.connections) }
            expect(exportFile('aria', 'Aria', choice, summary).name.endsWith('.vz')).toBe(row.archive)
        })
})

describe('an item’s row', () => {
    it('says when a schedule runs', () => {
        expect(timingOf({ cron: '0 8 * * *' })).toBe('Every day')
        expect(timingOf({ at: '2027-01-05T08:00:00Z' })).toMatch(/^Once, /)
        expect(timingOf(null)).toBeUndefined()
    })

    it('tells apart items with one name', () => {
        expect([...sharedNames([{ name: 'a' }, { name: 'b' }, { name: 'a' }])]).toEqual(['a'])
    })
})
