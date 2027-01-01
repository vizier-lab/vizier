import { AgentFileCard, DropZone, HELD_SCALE, motionDurations, motionEases } from '@vizier/design'
import { useEffect, useRef } from 'react'
import { createPortal } from 'react-dom'
import { useNavigate } from 'react-router'
import { useImportDrop, useImportDrops } from '../../../lib/importDrop'
import { useMobile } from '../../../lib/useMobile'
import { useCapabilities } from '../../../stores/capabilities'
import { useSession } from '../../../stores/session'
import { openImportFile } from '../../shell/openImportFile'

/** The held card's size, how far it hangs from the pointer, and the least it keeps from the window's edge. */
const CARD = { width: 240 * HELD_SCALE, height: 336 * HELD_SCALE }
const HANG = { x: 20, y: 16 }
const EDGE = 10
/** How long a dropped card waits for the import page, which may still be loading. */
const WAIT_MS = 1500

const placed = ({ x, y }: { x: number; y: number }) => {
    const left = Math.min(x + HANG.x, window.innerWidth - CARD.width - EDGE)
    const top = Math.min(y + HANG.y, window.innerHeight - CARD.height - EDGE)
    return `translate(${left}px, ${top}px) scale(${HELD_SCALE})`
}

/**
 * Importing by dropping a file. A browser says nothing about a file until it is let go
 * of, so what is held shows as the back of a card, which then goes to its place on the import page.
 */
export function ImportDrop({ railOnly = false }: { railOnly?: boolean }) {
    const navigate = useNavigate()
    const mayAgent = useSession((s) => s.can('agents:create'))
    const appsOn = useCapabilities((s) => s.apps)
    const phone = useMobile()
    const { held, landing } = useImportDrop()
    const card = useRef<HTMLDivElement>(null)
    useImportDrops(mayAgent || appsOn, railOnly, (files) => void openImportFile(files, navigate))

    useEffect(() => {
        if (!landing) return
        const done = () => useImportDrop.setState({ landing: null })
        if (phone || window.matchMedia('(prefers-reduced-motion: reduce)').matches) return done()
        const started = performance.now()
        let flight: Animation | undefined
        let frame = 0
        const find = () => {
            const slot = document.querySelector('[data-import-card]')?.getBoundingClientRect()
            if (slot && card.current) {
                flight = card.current.animate(
                    { transform: [placed(landing), `translate(${slot.left}px, ${slot.top}px) scale(1)`] },
                    { duration: motionDurations.slow * 1500, easing: `cubic-bezier(${motionEases.arrive.join(',')})`, fill: 'forwards' }
                )
                flight.onfinish = done
            } else if (performance.now() - started > WAIT_MS) done()
            else frame = requestAnimationFrame(find)
        }
        find()
        return () => {
            cancelAnimationFrame(frame)
            flight?.cancel()
        }
    }, [landing, phone])

    const at = held ?? landing
    return (
        <>
            {held?.cover && createPortal(<DropZone look="cover" active wordless />, held.cover)}
            {at &&
                createPortal(
                    <div ref={card} className="pointer-events-none fixed top-0 left-0 z-50 origin-top-left" style={{ transform: placed(at) }}>
                        <AgentFileCard
                            state={held ? 'held' : 'reading'}
                            label="Drop to import"
                            hint={appsOn ? 'An agent or app file' : 'An agent file'}
                            at={{ x: at.x / window.innerWidth, y: at.y / window.innerHeight }}
                            className={held ? 'transition-transform duration-150 motion-reduce:transform-none' : undefined}
                            style={held ? { transform: `perspective(900px) rotateX(${(0.5 - at.y / window.innerHeight) * 10}deg) rotateY(${(at.x / window.innerWidth - 0.5) * 14}deg)` } : undefined}
                        />
                    </div>,
                    document.body
                )}
        </>
    )
}
