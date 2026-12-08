import { describe, expect, it } from 'vitest'
import { areaOf } from './area'

const box = (x: number, y: number, width: number, height: number) => ({ x, y, width, height }) as DOMRect

describe('areaOf', () => {
    it('is in physical pixels', () => {
        expect(areaOf(box(90, 40, 1100, 700), 1.5, 12)).toEqual({ x: 135, y: 60, width: 1650, height: 1050, radius: 18 })
    })

    it('rounds the edges, so the far one does not drift by the near one’s rounding', () => {
        expect(areaOf(box(10.3, 0, 100.4, 50), 1.25, 0)).toEqual({ x: 13, y: 0, width: 125, height: 63, radius: 0 })
    })
})
