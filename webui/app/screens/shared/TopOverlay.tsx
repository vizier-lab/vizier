import { createContext, useContext, useEffect, useRef, useState, type CSSProperties, type ReactNode, type Ref } from 'react'
import { useHeight } from '../../lib/useHeight'
import { ConnectionBanner } from './ConnectionBanner'

type Props = {
    children: ReactNode
    /**
     * Banners, under the header and not part of it: each floats as a card of its own, with the page
     * passing behind. What it holds is one or more wrappers with the banners inside.
     */
    below?: ReactNode
    ref?: Ref<HTMLElement>
    /** The page has been scrolled, so something is under this: it turns solid, with a soft shadow. */
    scrolled: boolean
    /** What it holds has a shadow of its own, as the phone's header does: no second one. */
    ownShadow?: boolean
    /** Keep it in its own row instead, with nothing scrolling under it. */
    still?: boolean
}

/**
 * Holds what floats at the top of a page while the page scrolls under it. Nothing marks it until
 * then. Its parent is `relative`, and what scrolls starts below it.
 */
export function TopOverlay({ children, below, ref, scrolled, ownShadow, still }: Props) {
    const over = scrolled && !still
    return (
        <div
            ref={ref as Ref<HTMLDivElement>}
            data-scrolled={over || undefined}
            className={still ? 'shrink-0' : 'pointer-events-none absolute inset-x-0 top-0 z-20'}
        >
            <div className="relative">
                {!still && (
                    <div
                        aria-hidden
                        className={`absolute inset-x-0 -top-1 bottom-0 transition-opacity duration-150 motion-reduce:transition-none ${ownShadow ? 'bg-panel' : 'surface-under-bar'} ${over ? '' : 'opacity-0'}`}
                    />
                )}
                <div className="relative [&>*]:pointer-events-auto">{children}</div>
            </div>
            {/* Only the cards take the pointer: the page beside them can still be used. */}
            {below && <div className={`relative [&>*>*]:pointer-events-auto ${over ? '[&>*>*]:shadow-lift' : ''}`}>{below}</div>}
        </div>
    )
}

const ReportScrolled = createContext<(scrolled: boolean) => void>(() => {})

/**
 * For a page that scrolls under its bar: the bar, and the height it takes as `--page-top`, so that
 * the content starts below it. What scrolls is a `PageScroller`.
 */
export function ScrollUnder({ bar, children }: { bar: ReactNode; children: ReactNode }) {
    const [ref, height] = useHeight(56)
    const [scrolled, setScrolled] = useState(false)
    return (
        <div className="relative flex min-h-0 flex-1 flex-col" style={{ '--page-top': `${height}px` } as CSSProperties}>
            <TopOverlay ref={ref} scrolled={scrolled} below={<ConnectionBanner />}>
                {bar}
            </TopOverlay>
            <ReportScrolled value={setScrolled}>{children}</ReportScrolled>
        </div>
    )
}

/** What scrolls in a page. In a `ScrollUnder` it starts below the bar, and tells it when it has scrolled. */
export function PageScroller({ children }: { children: ReactNode }) {
    const report = useContext(ReportScrolled)
    const ref = useRef<HTMLDivElement>(null)
    // One scroller can take another's place under the same bar, and starts at its own position.
    useEffect(() => report((ref.current?.scrollTop ?? 0) > 0), [report])
    return (
        <div
            ref={ref}
            onScroll={(e) => {
                // React hands scrolls inside the page (a menu, a table) on to here as well.
                if (e.target === e.currentTarget) report(e.currentTarget.scrollTop > 0)
            }}
            className="flex min-h-0 flex-1 flex-col overflow-y-auto pt-(--page-top,0px) scroll-pt-(--page-top,0px)"
        >
            {children}
        </div>
    )
}
