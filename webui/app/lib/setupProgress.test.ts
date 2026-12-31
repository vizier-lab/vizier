import { describe, expect, it } from 'vitest'
import type { SetupState } from '../api/endpoints/agents'
import { setupLine } from './setupProgress'

const MB = 1024 * 1024
const setup = (over: Partial<SetupState> = {}): SetupState => ({
    agent_id: 'scout',
    phase: 'downloading',
    message: 'Downloading speech model',
    downloads: [{ kind: 'tts', completed: 25 * MB, total: 100 * MB }],
    ...over,
})

describe('setupLine', () => {
    it('has no progress while nothing is downloaded', () => {
        expect(setupLine(undefined, undefined)).toEqual({ step: 'Building tools', downloading: false })
        expect(setupLine(setup({ phase: 'starting', message: 'Loading', downloads: [] }), undefined)).toEqual({ step: 'Loading', downloading: false })
    })

    it('gives the size, the share and the time left', () => {
        const line = setupLine(setup(), [
            { at: 0, progress: 0.05 },
            { at: 20_000, progress: 0.25 },
        ])
        expect(line).toMatchObject({ step: 'Downloading speech model', percent: 25, figures: '2 min left · 25%', downloading: true })
        expect(line.size).toMatch(/ of /)
    })

    it('has no share while the size is unknown', () => {
        const line = setupLine(setup({ downloads: [{ kind: 'tts', completed: 0, total: 0 }] }), undefined)
        expect(line).toMatchObject({ percent: undefined, figures: undefined, size: undefined, downloading: true })
    })

    it('leaves the size out when there are several, and a failed one altogether', () => {
        const done = { kind: 'stt', completed: 75, total: 100 }
        expect(setupLine(setup({ downloads: [...setup().downloads, done] }), undefined)).toMatchObject({ percent: 50, size: undefined })
        expect(setupLine(setup({ downloads: [...setup().downloads, { ...done, error: 'offline' }] }), undefined).percent).toBe(25)
        expect(setupLine(setup({ downloads: [{ ...done, error: 'offline' }] }), undefined).downloading).toBe(false)
    })

    it('is not downloading once the setup ended', () => {
        expect(setupLine(setup({ phase: 'ready' }), undefined).downloading).toBe(false)
    })
})
