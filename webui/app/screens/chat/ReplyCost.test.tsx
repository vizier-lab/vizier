// @vitest-environment happy-dom
import { act } from 'react'
import { createRoot } from 'react-dom/client'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { ReplyCost } from '@vizier/design'

;(globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true
globalThis.ResizeObserver ??= class {
    observe() {}
    unobserve() {}
    disconnect() {}
}

let host: HTMLDivElement
let root: ReturnType<typeof createRoot>

beforeEach(() => {
    vi.useFakeTimers()
    host = document.body.appendChild(document.createElement('div'))
    root = createRoot(host)
    act(() => root.render(<ReplyCost label="~$0.07" sections={[{ title: 'Image generation', rows: [{ label: 'venice/seedream', amount: '×1', cost: '$0.030' }] }]} />))
})
afterEach(() => {
    act(() => root.unmount())
    host.remove()
    vi.useRealTimers()
})

const trigger = () => host.querySelector('button')!
const panel = () => document.querySelector('[role="dialog"]')
const closeButton = () => document.querySelector('[aria-label="Close"]')
// React builds enter and leave from the over and out events.
const point = (type: 'pointerover' | 'pointerout') => act(() => void trigger().dispatchEvent(new MouseEvent(type, { bubbles: true })))
const wait = () => act(() => void vi.advanceTimersByTime(200))

describe("a reply's cost breakdown", () => {
    it('opens on hover and closes when the pointer leaves', () => {
        point('pointerover')
        wait()
        expect(panel()?.textContent).toContain('venice/seedream')
        expect(closeButton()).toBeNull()
        point('pointerout')
        wait()
        expect(panel()).toBeNull()
    })

    it('stays open with a close once pressed, until Escape', () => {
        act(() => trigger().click())
        point('pointerout')
        wait()
        expect(panel()).not.toBeNull()
        expect(closeButton()).not.toBeNull()
        act(() => void document.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape' })))
        expect(panel()).toBeNull()
    })

    it('closes on a press outside', () => {
        act(() => trigger().click())
        act(() => void document.body.dispatchEvent(new MouseEvent('pointerdown', { bubbles: true })))
        expect(panel()).toBeNull()
    })
})
