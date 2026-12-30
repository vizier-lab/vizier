import { PageCrown } from '@vizier/design'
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
    /** The page has been scrolled, so something passes behind the banners, which then stand above it. */
    scrolled: boolean
    /** The phone's header, which is a bar with a shadow of its own: nothing shows through it. */
    solid?: boolean
    /** Measures the header without its banners. */
    barRef?: Ref<HTMLDivElement>
    /** Keep it in its own row instead, with nothing scrolling under it. */
    still?: boolean
}

/**
 * Holds what floats at the top of a page while the page scrolls under it. Nothing marks it: what
 * scrolls starts below it and goes out behind it (`melt-under`). Its parent is `relative`.
 */
export function TopOverlay({ children, below, ref, scrolled, solid, barRef, still }: Props) {
    const over = scrolled && !still
    return (
        <div
            ref={ref as Ref<HTMLDivElement>}
            className={still ? 'shrink-0' : 'pointer-events-none absolute inset-x-0 top-0 z-20'}
        >
            <div ref={barRef} className="relative">
                {solid && !still && (
                    <div
                        aria-hidden
                        className={`absolute inset-x-0 -top-1 bottom-0 bg-panel transition-opacity duration-150 motion-reduce:transition-none ${over ? '' : 'opacity-0'}`}
                    />
                )}
                <div className="relative [&>*]:pointer-events-auto">{children}</div>
            </div>
            {/* Only the cards take the pointer: the page beside them can still be used. */}
            {below && <div className={`relative [&>*>*]:pointer-events-auto ${over ? '[&>*>*]:shadow-lift' : ''}`}>{below}</div>}
        </div>
    )
}

const Scrolled = createContext<{ scrolled: boolean; report?: (scrolled: boolean) => void }>({ scrolled: false })

/**
 * For a page that scrolls under its bar: the bar, and the height it takes as `--page-top`, so that
 * the content starts below it. What scrolls is a `PageScroller`.
 */
export function ScrollUnder({ bar, children }: { bar: ReactNode; children: ReactNode }) {
    const [ref, height] = useHeight(56)
    const [barRef, barHeight] = useHeight(56)
    const [scrolled, setScrolled] = useState(false)
    return (
        <div className="relative isolate flex min-h-0 flex-1 flex-col" style={{ '--page-top': `${height}px`, '--melt-at': `${barHeight}px` } as CSSProperties}>
            <PageCrown />
            <TopOverlay ref={ref} barRef={barRef} scrolled={scrolled} below={<ConnectionBanner />}>
                {bar}
            </TopOverlay>
            <Scrolled value={{ scrolled, report: setScrolled }}>{children}</Scrolled>
        </div>
    )
}

/** What scrolls in a page. In a `ScrollUnder` it starts below the bar, and tells it when it has scrolled. */
export function PageScroller({ children }: { children: ReactNode }) {
    const { scrolled, report } = useContext(Scrolled)
    const ref = useRef<HTMLDivElement>(null)
    // One scroller can take another's place under the same bar, and starts at its own position.
    useEffect(() => report?.((ref.current?.scrollTop ?? 0) > 0), [report])
    return (
        <div
            ref={ref}
            onScroll={(e) => {
                // React hands scrolls inside the page (a menu, a table) on to here as well.
                if (e.target === e.currentTarget) report?.(e.currentTarget.scrollTop > 0)
            }}
            data-melting={scrolled || undefined}
            // Without a bar over it there is nothing to go out behind.
            className={`flex min-h-0 flex-1 flex-col overflow-y-auto pt-(--page-top,0px) scroll-pt-[calc(var(--page-top,0px)+20px)] ${report ? 'melt-under' : ''}`}
        >
            {children}
        </div>
    )
}
