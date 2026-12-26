import { createContext, useContext, useState, type ReactNode } from 'react'
import { motion, useReducedMotion } from 'motion/react'
import { motionDurations, motionEases } from '@vizier/design'

/**
 * Motion for the app's own composition: things that arrive (a message, a row,
 * a panel) rise into place; things that leave fade out. The design library
 * owns the surfaces; these are the pieces the app composes around them.
 *
 * Every animation here is transform and opacity only, and the app's
 * MotionProvider honours prefers-reduced-motion: the movement goes, the
 * change stays.
 */

type EnterProps = {
    /** Seconds to wait before arriving; used for sibling staggers. */
    delay?: number
    /** How far below its resting place it starts, in pixels. */
    y?: number
    className?: string
    children: ReactNode
}

/** Content that arrives: it rises and fades in. */
export function Enter({ delay = 0, y = 6, className, children }: EnterProps) {
    return (
        <motion.div
            className={className}
            initial={{ opacity: 0, y }}
            animate={{
                opacity: 1,
                y: 0,
                transition: {
                    duration: motionDurations.base,
                    ease: motionEases.arrive,
                    delay,
                },
            }}
        >
            {children}
        </motion.div>
    )
}

/** A small arrival for chips and counters: it pops into place. */
export function Pop({ delay = 0, className, children }: Omit<EnterProps, 'y'>) {
    return (
        <motion.div
            className={className}
            initial={{ opacity: 0, scale: 0.9 }}
            animate={{
                opacity: 1,
                scale: 1,
                transition: {
                    duration: motionDurations.base,
                    ease: motionEases.arrive,
                    delay,
                },
            }}
        >
            {children}
        </motion.div>
    )
}

/** Whether what is around is arriving now, rather than already there when the page opened. */
const Arriving = createContext(false)

/**
 * A message that arrives in the chat: it comes into focus, fading in while a slight blur clears,
 * with no movement, so nothing shifts under the reader's eye. `instant`: it was already there
 * (history that loaded with the page), so it is simply drawn.
 */
export function Focus({ instant = false, className, children }: { instant?: boolean; className?: string; children: ReactNode }) {
    // The blur is motion too: under reduced motion only the fade is left.
    const still = useReducedMotion()
    const [arriving] = useState(!instant)
    return (
        <motion.div
            className={className}
            initial={instant ? false : { opacity: 0, filter: still ? 'none' : 'blur(6px)' }}
            animate={{
                opacity: 1,
                filter: 'none',
                transition: { duration: motionDurations.slow, ease: motionEases.arrive },
            }}
        >
            <Arriving.Provider value={arriving}>{children}</Arriving.Provider>
        </motion.div>
    )
}

/** Files an arriving message brings: they are set down just after its words, from slightly above. */
export function Settle({ children }: { children: ReactNode }) {
    const arriving = useContext(Arriving)
    return (
        <motion.div
            initial={arriving ? { opacity: 0, y: -6 } : false}
            animate={{ opacity: 1, y: 0, transition: { duration: motionDurations.slow, ease: motionEases.arrive, delay: motionDurations.fast } }}
        >
            {children}
        </motion.div>
    )
}

/**
 * The stagger for a list that arrives as a list: each item waits a beat on
 * the one before it, and the whole run is capped so a long list never keeps
 * the reader waiting.
 */
export function stagger(index: number, step = 0.03, cap = 0.24): number {
    return Math.min(index * step, cap)
}
