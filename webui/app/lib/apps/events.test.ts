import { describe, expect, it, vi } from 'vitest'
import { emitAppData, onAppData } from './events'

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
