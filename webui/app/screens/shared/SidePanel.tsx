import { InsetPanel, SlideOver } from '@vizier/design'
import { useContext, useEffect, useId, useLayoutEffect, useRef, type ReactNode } from 'react'
import { createPortal } from 'react-dom'
import { somethingOpen } from '../../lib/overlay'
import { SideInsetContext, type SideInset } from '../../lib/sideInset'

type Props = {
    open: boolean
    title: string
    /** In the title's place: the tabs of a panel that holds several things. */
    bar?: ReactNode
    /** It stays open while the person works beside it: it takes no focus, and Escape closes it only from inside. */
    standing?: boolean
    onClose: () => void
    /** Actions that stay at the foot. */
    footer?: ReactNode
    children: ReactNode
}

/**
 * What a page shows beside itself: an inset next to the page on a wide screen, which stays in use,
 * and a panel over it on a phone.
 */
export function SidePanel({ open, bar, standing, children, ...panel }: Props) {
    const slot = useContext(SideInsetContext)
    if (!slot)
        return (
            <SlideOver open={open} {...panel}>
                {bar}
                {children}
            </SlideOver>
        )
    return open ? (
        <Beside slot={slot} bar={bar} standing={standing} {...panel}>
            {children}
        </Beside>
    ) : null
}

function Beside({ slot, title, bar, standing, onClose, footer, children }: Omit<Props, 'open'> & { slot: SideInset }) {
    const { host, claim, release } = slot
    const id = useId()
    const panel = useRef<HTMLDivElement>(null)

    useLayoutEffect(() => claim(id, title), [claim, id, title])
    useLayoutEffect(() => () => release(id), [release, id])

    // Opening it goes to it, and closing it goes back to what opened it.
    useEffect(() => {
        if (!host || standing) return
        const from = document.activeElement
        const inside = host
        panel.current?.focus({ preventScroll: true })
        return () => {
            const now = document.activeElement
            if (from instanceof HTMLElement && from.isConnected && (now === document.body || inside.contains(now))) from.focus({ preventScroll: true })
        }
    }, [host, standing])

    const close = useRef(onClose)
    useEffect(() => {
        close.current = onClose
    })
    useEffect(() => {
        // Seen on the way down, while what Escape is meant for is still open.
        const key = (e: KeyboardEvent) => {
            if (e.key !== 'Escape' || somethingOpen() || (standing && !panel.current?.contains(document.activeElement))) return
            // Used up here: the reply behind the panel goes on.
            e.preventDefault()
            close.current()
        }
        document.addEventListener('keydown', key, true)
        return () => document.removeEventListener('keydown', key, true)
    }, [standing])

    if (!host) return null
    return createPortal(
        <InsetPanel ref={panel} title={title} bar={bar} footer={footer} onClose={onClose}>
            {children}
        </InsetPanel>,
        host
    )
}
