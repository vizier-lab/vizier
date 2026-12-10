import { describe, expect, it } from 'vitest'
import type { BrowserInput } from '../../api/transport'
import { inputSender, merge } from './input'

const move = (x: number): BrowserInput => ({ kind: 'mouse', type: 'move', x, y: 0, button: 'none', buttons: 0, clickCount: 0, modifiers: 0 })
const down: BrowserInput = { kind: 'mouse', type: 'down', x: 5, y: 5, button: 'left', buttons: 1, clickCount: 1, modifiers: 0 }
const wheel = (dy: number): BrowserInput => ({ kind: 'wheel', x: 1, y: 1, dx: 0, dy, modifiers: 0 })

describe('the person’s input', () => {
    it('merges moves and wheel turns, never presses', () => {
        expect(merge(move(1), move(2))).toEqual(move(2))
        expect(merge(wheel(10), wheel(15))).toMatchObject({ dy: 25 })
        expect(merge(move(1), down)).toBeUndefined()
        expect(merge(down, down)).toBeUndefined()
    })

    it('sends in order, one at a time, merging what waits', async () => {
        const sent: BrowserInput[] = []
        let release = () => {}
        const send = (input: BrowserInput) => {
            sent.push(input)
            return new Promise<void>((resolve) => (release = resolve))
        }
        const queue = inputSender(send)
        queue(down)
        queue(move(1))
        queue(move(2))
        queue(move(3))
        expect(sent).toEqual([down])
        release()
        await new Promise((r) => setTimeout(r, 0))
        expect(sent).toEqual([down, move(3)])
    })
})
