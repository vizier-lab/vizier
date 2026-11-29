import { describe, expect, it } from 'vitest'
import {
    functionsOff,
    missingLines,
    needLabels,
    noDriverMessage,
    requirementLabel,
    setUpPath,
    type DriverOption,
    type Report,
} from './drivers'

const gap = (requirement: string, reason: string, kind: 'integrations' | 'secrets' | 'model', functions: string[] = []) => ({
    requirement,
    reason,
    fix: { kind, agent_id: 'quill' },
    functions,
})

const quill: Report = {
    ready: false,
    met: ['tools:time'],
    gaps: [
        gap('mcp:google-calendar', 'google-calendar server not set up', 'integrations', ['sync', 'morning']),
        gap('secret:CAL_TOKEN', 'secret CAL_TOKEN not set', 'secrets', ['sync']),
    ],
}

describe('the driver picker', () => {
    it('names a requirement by what it is', () => {
        expect(['tools:time', 'tool:helper', 'secret:CAL_TOKEN', 'model:vision'].map(requirementLabel)).toEqual([
            'time',
            'helper',
            'secret: CAL_TOKEN',
            'model: vision',
        ])
    })

    it('lists every need once, whoever meets it', () => {
        const option = (report: Report) => ({ agent_id: 'a', name: 'A', current: false, report }) as DriverOption
        const archivist: Report = {
            ready: true,
            gaps: [],
            met: ['mcp:google-calendar', 'secret:CAL_TOKEN', 'tools:time'],
        }
        expect(needLabels([option(archivist), option(quill)])).toEqual(['mcp: google-calendar', 'secret: CAL_TOKEN', 'time'])
        expect(needLabels([])).toEqual([])
    })

    it('says which requirement a reason is about when the reason does not', () => {
        expect(missingLines(quill)).toEqual(['google-calendar server not set up', 'secret CAL_TOKEN not set'])
        const offered: Report = { ready: false, met: [], gaps: [gap('tools:time', 'does not offer current_time', 'model')] }
        expect(missingLines(offered)).toEqual(['time does not offer current_time'])
    })

    it('counts each function that is off once', () => {
        expect(functionsOff(quill)).toBe(2)
    })

    it('says why an app has no driver and what waits for one', () => {
        expect(noDriverMessage({ name: 'Archivist', deleted: true }, { schedules: [{}], functions: [{}, {}] })).toBe(
            'Archivist was deleted. The app and its data still work; its chat, 1 schedule and 2 functions are paused until you choose a driver.'
        )
        expect(noDriverMessage({ name: 'Scout', deleted: false }, { functions: [{}] })).toBe(
            'You can no longer use Scout. The app and its data still work; its chat and 1 function are paused until you choose a driver.'
        )
        expect(noDriverMessage(null, {})).toBe('The app and its data still work; its chat is paused until you choose a driver.')
    })

    it('leads to where the first lacking thing is set up', () => {
        const only = (requirement: string, kind: 'integrations' | 'secrets' | 'model'): Report => ({
            ready: false,
            met: [],
            gaps: [gap(requirement, 'x', kind)],
        })
        expect(setUpPath('quill', quill)).toBe('/quill/integrations/mcp')
        expect(setUpPath('quill', only('addon:brave_search', 'integrations'))).toBe('/quill/integrations/addons')
        expect(setUpPath('quill', only('secret:X', 'secrets'))).toBe('/quill/secrets')
        expect(setUpPath('quill', only('model:vision', 'model'))).toBe('/quill/config')
    })
})
