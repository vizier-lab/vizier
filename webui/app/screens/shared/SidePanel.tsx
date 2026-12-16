import { InsetPanel, SlideOver } from '@vizier/design'
import { useContext, useEffect, useId, useLayoutEffect, useRef, type ReactNode } from 'react'
import { createPortal } from 'react-dom'
import { SideInsetContext, type SideInset } from '../../lib/sideInset'

type Props = {
    open: boolean
    title: string
    onClose: () => void
    /** Actions that stay at the foot. */
    footer?: ReactNode
    children: ReactNode
}

/**
 * What a page shows beside itself: an inset next to the page on a wide screen, which stays in use,
 * and a panel over it on a phone.
 */
export function SidePanel({ open, ...panel }: Props) {
    const slot = useContext(SideInsetContext)
    if (!slot) return <SlideOver open={open} {...panel} />
    return open ? <Beside slot={slot} {...panel} /> : null
}

/** Anything open over the page, which Escape closes before the panel. */
const OVER = 'dialog[open], [role=dialog], [role=menu], [role=listbox], [data-floating]'

function Beside({ slot, title, onClose, footer, children }: Omit<Props, 'open'> & { slot: SideInset }) {
    const { host, claim, release } = slot
    const id = useId()
    const panel = useRef<HTMLDivElement>(null)

    useLayoutEffect(() => claim(id, title), [claim, id, title])
    useLayoutEffect(() => () => release(id), [release, id])

    // Opening it goes to it, and closing it goes back to what opened it.
    useEffect(() => {
        if (!host) return
        const from = document.activeElement
        const inside = host
        panel.current?.focus({ preventScroll: true })
        return () => {
            const now = document.activeElement
            if (from instanceof HTMLElement && from.isConnected && (now === document.body || inside.contains(now))) from.focus({ preventScroll: true })
        }
    }, [host])

    const close = useRef(onClose)
    useEffect(() => {
        close.current = onClose
    })
    useEffect(() => {
        // Seen on the way down, while what Escape is meant for is still open.
        const key = (e: KeyboardEvent) => {
            if (e.key === 'Escape' && !document.querySelector(OVER)) close.current()
        }
        document.addEventListener('keydown', key, true)
        return () => document.removeEventListener('keydown', key, true)
    }, [])

    if (!host) return null
    return createPortal(
        <InsetPanel ref={panel} title={title} footer={footer} onClose={onClose}>
            {children}
        </InsetPanel>,
        host
    )
}
