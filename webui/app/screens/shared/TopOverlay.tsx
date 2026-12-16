import type { CSSProperties, ReactNode, Ref } from 'react'
import { useHeight } from '../../lib/useHeight'
import { ConnectionBanner } from './ConnectionBanner'

type Props = {
    children: ReactNode
    ref?: Ref<HTMLElement>
    /** Keep it in its own row instead, with nothing scrolling under it. */
    still?: boolean
}

/**
 * Holds what floats at the top of a page while the page scrolls under it, over a fade to the
 * panel's colour. Its parent is `relative`, and what scrolls starts below it.
 */
export function TopOverlay({ children, ref, still }: Props) {
    return (
        <div ref={ref as Ref<HTMLDivElement>} className={still ? 'shrink-0' : 'pointer-events-none absolute inset-x-0 top-0 z-20'}>
            {!still && <div aria-hidden className="absolute inset-x-0 -top-1 bottom-0 bg-gradient-to-b from-panel from-70% to-transparent" />}
            <div className="relative [&>*]:pointer-events-auto">{children}</div>
        </div>
    )
}

/**
 * For a page that scrolls under its bar: the bar, and the height it takes as `--page-top`, so that
 * the content starts below it. Goes with `UNDER_BAR` on the scroller.
 */
export function ScrollUnder({ bar, children }: { bar: ReactNode; children: ReactNode }) {
    const [ref, height] = useHeight(76)
    return (
        <div className="relative flex min-h-0 flex-1 flex-col" style={{ '--page-top': `${height}px` } as CSSProperties}>
            <TopOverlay ref={ref}>
                {bar}
                <ConnectionBanner />
            </TopOverlay>
            {children}
        </div>
    )
}

export const UNDER_BAR = 'pt-(--page-top,0px) scroll-pt-(--page-top,0px)'
