import { Icon, PageBar, PageHeader, type PageHeaderProps } from '@vizier/design'
import type { ReactNode } from 'react'
import { useMobile } from '../../lib/useMobile'
import { Link } from 'react-router'
import { NotificationsBell } from './NotificationsBell'
import { ConnectionBanner } from './ConnectionBanner'
import { ScrollUnder, UNDER_BAR } from './TopOverlay'
import { useSidebarToggle } from '../shell/sidebarToggle'

type Props = Omit<PageHeaderProps, 'children' | 'size'> & {
    children?: ReactNode
    /**
     * `full` (the default) uses the whole width, as Chat does; `narrow` holds a form to a readable
     * measure and `wide` a table or list to a comfortable one, both centred under the header.
     * (`workspace` is `full`.) `column` is `narrow` for sections one under another, which bring
     * their own rules and space; `gallery` is the same for cards and a calendar.
     */
    width?: 'narrow' | 'wide' | 'workspace' | 'full' | 'column' | 'gallery'
    /** The body is panes that fill the page and scroll themselves (a map, an editor): no gutter, no page scroll, and it starts below the bar. */
    fill?: boolean
    /** A sub-page (an editor, one item) goes back to its parent page. */
    back?: { href: string; label: string; /** Navigation state to hand on, e.g. the way back past it. */ state?: unknown }
}

const WIDTHS = { narrow: 'max-w-3xl gap-24', wide: 'max-w-5xl gap-24', workspace: 'gap-24', full: 'gap-24', column: 'max-w-3xl min-h-full', gallery: 'max-w-5xl min-h-full' } as const

/**
 * The standard page: its title in the corner, its actions in a floating box, and a body that scrolls under both.
 * On a phone the top bar floats instead, and this is a plain row below it whose actions wrap under
 * the title rather than crowding it.
 */
export function PageFrame({ children, width = 'full', fill, back, description, actions, ...header }: Props) {
    // The phone top bar carries the bell there; one control per screen.
    const mobile = useMobile()
    const toggle = useSidebarToggle()
    const bar = (
        <PageBar
            wrap
            lead={toggle}
            actions={
                (actions || !mobile) && (
                    <>
                        {actions}
                        {!mobile && <NotificationsBell />}
                    </>
                )
            }
        >
            {back && (
                <Link
                    to={back.href}
                    state={back.state}
                    aria-label={`Back to ${back.label}`}
                    title={`Back to ${back.label}`}
                    className="-mr-4 -ml-8 grid size-32 shrink-0 place-items-center rounded-md text-muted hover:bg-raised hover:text-fg"
                >
                    <Icon name="chevron-left" size={17} />
                </Link>
            )}
            <PageHeader {...header} size="bar" />
        </PageBar>
    )
    if (fill)
        return (
            <div className="flex min-h-0 flex-1 flex-col">
                {bar}
                {!mobile && <ConnectionBanner />}
                <div className="flex min-h-0 flex-1 flex-col">{children}</div>
            </div>
        )
    const body = (
        <div className={`flex min-h-0 flex-1 flex-col overflow-y-auto ${UNDER_BAR}`}>
            <div className={`mx-auto flex w-full flex-col px-16 py-20 sm:px-24 sm:py-24 ${WIDTHS[width]}`}>
                {description && <p className="type-ui-para text-muted">{description}</p>}
                {children}
            </div>
        </div>
    )
    // On a phone the bar is a plain row, and the shell says there when the connection is lost.
    if (mobile)
        return (
            <div className="flex min-h-0 flex-1 flex-col">
                {bar}
                {body}
            </div>
        )
    return <ScrollUnder bar={bar}>{body}</ScrollUnder>
}
