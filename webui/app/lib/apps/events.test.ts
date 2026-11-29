import { describe, expect, it, vi } from 'vitest'
import { emitAppData, onAppData, parseAppFrame } from './events'

describe('parseAppFrame', () => {
    it('reads each app frame', () => {
        expect(parseAppFrame({ app_data_changed: { app_id: 'ap_1', tables: ['habit', 3] } })).toEqual({ type: 'data', appId: 'ap_1', tables: ['habit'] })
        expect(parseAppFrame({ app_version_saved: { app_id: 'ap_1', version: 2 } })).toEqual({ type: 'version', appId: 'ap_1', version: 2 })
        expect(parseAppFrame({ app_driver_changed: { app_id: 'ap_1', driver: null } })).toEqual({ type: 'driver', appId: 'ap_1', driver: null })
        expect(parseAppFrame({ app_badge: { app_id: 'ap_1', badge: 3 } })).toEqual({ type: 'badge', appId: 'ap_1', badge: 3 })
        expect(parseAppFrame({ app_lock: { app_id: 'ap_1', locked: true } })).toEqual({ type: 'lock', appId: 'ap_1', locked: true })
        expect(parseAppFrame({ app_changed: { app_id: 'ap_1' } })).toEqual({ type: 'changed', appId: 'ap_1' })
        expect(parseAppFrame({ app_removed: { app_id: 'ap_1' } })).toEqual({ type: 'removed', appId: 'ap_1' })
    })
    it('ignores everything else', () => {
        expect(parseAppFrame({ content: 'ready' })).toBeNull()
        expect(parseAppFrame({ app_lock: {} })).toBeNull()
        expect(parseAppFrame(null)).toBeNull()
    })
})

describe('onAppData', () => {
    it('tells only the listeners of that app, until they leave', () => {
        const one = vi.fn()
        const two = vi.fn()
        const stop = onAppData('ap_1', one)
        onAppData('ap_2', two)
        emitAppData('ap_1', ['habit'])
        expect(one).toHaveBeenCalledWith(['habit'])
        expect(two).not.toHaveBeenCalled()
        stop()
        emitAppData('ap_1', ['habit'])
        expect(one).toHaveBeenCalledTimes(1)
    })
})
