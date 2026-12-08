// Where an element is on screen, for the shell to lay a system window over it.

import type { BrowserArea } from '../../api/transport'

/** The element's box in physical pixels of the window, which is what the system places by. */
export function areaOf(box: DOMRect, scale: number, radius: number): BrowserArea {
    const x = Math.round(box.x * scale)
    const y = Math.round(box.y * scale)
    return {
        x,
        y,
        width: Math.round((box.x + box.width) * scale) - x,
        height: Math.round((box.y + box.height) * scale) - y,
        radius: Math.round(radius * scale),
    }
}

/**
 * Report where `element` is, and again whenever that changes, until stopped. It looks every
 * frame because a box also moves without resizing (a dialog settling in, a change of display
 * scale), and reports only a box that has held for a frame, so nothing is placed mid-motion.
 */
export function followArea(element: Element, report: (area: BrowserArea) => void): () => void {
    let seen = ''
    let reported = ''
    let frame = requestAnimationFrame(function look() {
        const radius = parseFloat(getComputedStyle(element).borderBottomLeftRadius) || 0
        const area = areaOf(element.getBoundingClientRect(), window.devicePixelRatio, radius)
        const now = JSON.stringify(area)
        if (now === seen && now !== reported && area.width > 0 && area.height > 0) {
            reported = now
            report(area)
        }
        seen = now
        frame = requestAnimationFrame(look)
    })
    return () => cancelAnimationFrame(frame)
}
