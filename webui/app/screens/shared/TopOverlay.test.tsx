// @vitest-environment happy-dom
import { act } from 'react'
import { createRoot, type Root } from 'react-dom/client'
import { afterEach, beforeEach, describe, expect, it } from 'vitest'
import { PageScroller, ScrollUnder } from './TopOverlay'

;(globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true

let host: HTMLDivElement
let root: Root
beforeEach(() => {
    host = document.body.appendChild(document.createElement('div'))
    root = createRoot(host)
})
afterEach(() => {
    act(() => root.unmount())
    host.remove()
})

const scroller = () => host.querySelector<HTMLElement>('.overflow-y-auto')!
const scrollTo = (y: number) =>
    act(() => {
        scroller().scrollTop = y
        scroller().dispatchEvent(new Event('scroll'))
    })

describe('a page under its bar', () => {
    it('goes out below the title only while it is scrolled', () => {
        act(() => root.render(<ScrollUnder bar={<h1>Runs</h1>}><PageScroller>Rows</PageScroller></ScrollUnder>))
        expect(scroller().classList).toContain('melt-under')
        expect(scroller().hasAttribute('data-melting')).toBe(false)
        scrollTo(40)
        expect(scroller().hasAttribute('data-melting')).toBe(true)
        scrollTo(0)
        expect(scroller().hasAttribute('data-melting')).toBe(false)
    })

    it('does not where there is no bar over it', () => {
        act(() => root.render(<PageScroller>Rows</PageScroller>))
        scrollTo(40)
        expect(scroller().classList).not.toContain('melt-under')
    })
})
