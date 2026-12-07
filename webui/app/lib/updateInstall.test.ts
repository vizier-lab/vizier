import { describe, expect, it } from 'vitest'
import { installView } from './updateInstall'

describe('installView', () => {
    it('measures a download whose size is known', () => {
        const view = installView({ version: '0.18.0', progress: { stage: 'downloading', downloaded: 41_200_000, total: 66_500_000 } })
        expect(view.label).toBe('Downloading Vizier 0.18.0')
        expect(view.value).toBeCloseTo(61.95, 1)
        expect(view.detail).toBe('41.2 MB of 66.5 MB')
    })

    it('leaves the bar unmeasured when the size is unknown', () => {
        const view = installView({ version: '0.18.0', progress: { stage: 'downloading', downloaded: 12_000_000, total: null } })
        expect(view.value).toBeUndefined()
        expect(view.detail).toBe('12.0 MB so far')
    })

    it('leaves installing and restarting unmeasured', () => {
        expect(installView({ progress: { stage: 'installing' } })).toEqual({ label: 'Installing the update…', state: 'running' })
        expect(installView({ version: '0.18.0', progress: { stage: 'restarting' } }).value).toBeUndefined()
    })

    it('says what went wrong', () => {
        const view = installView({ version: '0.18.0', progress: { stage: 'failed', error: 'connection reset' } })
        expect(view).toEqual({ label: 'Vizier 0.18.0 could not be installed', state: 'failed', detail: 'connection reset' })
    })
})
