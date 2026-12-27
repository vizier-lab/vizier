import { useLayoutEffect, useRef, useState, type ReactNode } from 'react'
import { animate, useReducedMotion } from 'motion/react'
import { motionDurations, motionEases } from '@vizier/design'
import { Focus } from './motion'

/** The words that just left the message box, and where they stood in it. */
let leaving: { text: string; left: number; top: number; at: number } | null = null
/** A message drawn later than this (a slow connection) has lost its tie to the box. */
const FRESH = 500

/** Called as a message is sent, while its words are still in the box. */
export function leaveBox(text: string, field: HTMLElement | null | undefined) {
    if (!field) return
    const at = field.getBoundingClientRect()
    const pad = getComputedStyle(field)
    leaving = { text, left: at.left + parseFloat(pad.paddingLeft || '0'), top: at.top + parseFloat(pad.paddingTop || '0'), at: performance.now() }
}

const left = (text: string) => (leaving && leaving.text === text && performance.now() - leaving.at < FRESH ? leaving : null)

/**
 * A person's message as it arrives. One just sent from the box on this page travels from its words
 * there to its place, gaining its bubble on the way; any other comes into focus.
 */
export function Sent({ text, instant, children }: { text: string; instant?: boolean; children: ReactNode }) {
    const still = useReducedMotion()
    const [from] = useState(() => (still ? null : left(text)))
    const root = useRef<HTMLDivElement>(null)

    useLayoutEffect(() => {
        const box = root.current?.querySelector<HTMLElement>('[data-bubble]')
        const words = box?.querySelector<HTMLElement>('[data-words]')
        const meta = root.current?.querySelector<HTMLElement>('[data-meta]')
        const files = root.current?.querySelector<HTMLElement>('[data-attachments]')
        if (!from || !box || !words) return
        leaving = null
        // A copy travels: the list cuts off what is outside it, and the message box is over it.
        const copy = box.cloneNode(true) as HTMLElement
        const place = box.getBoundingClientRect()
        const inset = words.getBoundingClientRect()
        const start = { x: from.left - (inset.left - place.left), y: from.top - (inset.top - place.top) }
        const look = getComputedStyle(box)
        const [fill, edge] = [look.backgroundColor, look.borderTopColor]
        copy.setAttribute('aria-hidden', 'true')
        copy.inert = true
        Object.assign(copy.style, { position: 'fixed', left: '0', top: '0', width: `${place.width}px`, maxWidth: 'none', zIndex: '15', pointerEvents: 'none' })
        const draw = (p: number) => {
            // Read each frame: the list scrolls to its end and the box shrinks while this runs.
            const to = box.getBoundingClientRect()
            copy.style.transform = `translate(${start.x + (to.left - start.x) * p}px, ${start.y + (to.top - start.y) * p}px)`
            const filled = `${Math.min(100, p * 160)}%`
            copy.style.backgroundColor = `color-mix(in srgb, ${fill} ${filled}, transparent)`
            copy.style.borderColor = `color-mix(in srgb, ${edge} ${filled}, transparent)`
        }
        draw(0)
        document.body.append(copy)
        box.style.visibility = 'hidden'
        const land = () => {
            copy.remove()
            box.style.visibility = ''
        }
        const flight = animate(0, 1, { duration: motionDurations.slow, ease: motionEases.arrive, onUpdate: draw, onComplete: land })
        // What stays put (the name, the files) appears once the words are nearly there.
        const around = [meta, files].flatMap((el) => (el ? [animate(el, { opacity: [0, 1] }, { duration: motionDurations.base, delay: motionDurations.slow / 2 })] : []))
        return () => {
            flight.stop()
            around.forEach((a) => a.complete())
            land()
        }
    }, [from])

    if (!from) return <Focus instant={instant}>{children}</Focus>
    return <div ref={root}>{children}</div>
}
