// What a reply and a shared page draw the same way. `Markdown` and `ViewerMarkdown` add their own
// links, images and code to these.
import { Kbd, ProseTable, ReplyCallout, TaskMark, type ReplyCalloutKind } from '@vizier/design'
import type { ComponentProps, MouseEvent } from 'react'
import type ReactMarkdown from 'react-markdown'

type Components = NonNullable<ComponentProps<typeof ReactMarkdown>['components']>

/** Go to a footnote or back by scrolling: the address stays the page's own, with no fragment on it. */
export function scrollToTarget(e: MouseEvent<HTMLAnchorElement>) {
    const id = e.currentTarget.getAttribute('href')?.slice(1)
    const target = id ? document.getElementById(decodeURIComponent(id)) : null
    if (!target) return
    e.preventDefault()
    target.scrollIntoView({ block: 'center' })
}

export const proseElements: Components = {
    kbd: ({ children }) => <Kbd>{children}</Kbd>,
    // The one input markdown makes is a task's box. It reports; it can't be pressed.
    input: ({ checked }) => <TaskMark done={!!checked} />,
    table: ({ node: _n, ...p }) => (
        <ProseTable>
            <table {...p} />
        </ProseTable>
    ),
    aside: ({ node: _n, children, ...p }) => (
        <ReplyCallout kind={(p as { 'data-callout'?: ReplyCalloutKind })['data-callout'] ?? 'note'}>{children}</ReplyCallout>
    ),
}
