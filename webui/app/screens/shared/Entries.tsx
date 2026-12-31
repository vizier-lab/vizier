import { Button, EmptyState, EntryList, Pagination, SaveBar, SearchField, SettingsFold, SettingsSection } from '@vizier/design'
import { useState, type ComponentProps, type ReactNode } from 'react'
import { useNavigate, useSearchParams } from 'react-router'
import { PAGE_SIZE, pageCount } from '../../lib/paging'
import { useHere } from '../../lib/returnTo'
import { SidePanel } from './SidePanel'

/**
 * The parts the agent's pages are built from: sections of one-line rows, where a long group shows
 * its first rows and a true count, and the rest is a page with search and paging.
 */

/** How many rows a group shows before it is cut. A cut that would hide only one or two is not made. */
const FIRST = 10
export const isCut = (total: number, first = FIRST) => total > first + 2
/** A list longer than this gets a search field. */
export const needsSearch = (total: number) => total > FIRST + 2

/** Props for a row or link that opens another page, which can then lead back here. */
export function useGo() {
    const navigate = useNavigate()
    const here = useHere()
    return (href: string) => ({ href, onSelect: () => void navigate(href, { state: here }) })
}

/** The list a page is showing, in the URL: `q` searches it, `all` names the group shown in full. */
export type ListView = ReturnType<typeof useListView>
export function useListView() {
    const [params, setParams] = useSearchParams()
    const put = (key: string, value: string) =>
        setParams(
            (prev) => {
                const next = new URLSearchParams(prev)
                if (value) next.set(key, value)
                else next.delete(key)
                if (key !== 'page') next.delete('page')
                return next
            },
            { replace: true }
        )
    return {
        q: params.get('q') ?? '',
        all: params.get('all'),
        page: Math.max(1, Number(params.get('page')) || 1),
        setQ: (q: string) => put('q', q),
        setPage: (page: number) => put('page', page > 1 ? String(page) : ''),
    }
}

/** Whether every word typed is somewhere in these texts. */
export const hit = (q: string, ...texts: (string | null | undefined)[]) => {
    const text = texts.join(' ').toLowerCase()
    return q.toLowerCase().split(/\s+/).every((word) => text.includes(word))
}

/** The page's search, above its sections, with any other narrowing beside it. */
export function FindBar({ label, children, ...field }: { label: string; children?: ReactNode } & Pick<ComponentProps<typeof SearchField>, 'value' | 'onValueChange' | 'count'>) {
    return (
        <div className="flex flex-wrap items-center gap-8 pb-16">
            <SearchField aria-label={label} placeholder={label} className="min-w-200 flex-1" {...field} />
            {children}
        </div>
    )
}

type Render<T> = (item: T) => ReactNode

/** A group's first rows, then "Show all 140" to a page of its own (`all`) or in place. */
export function Group<T>({ label, items, render, all, allLabel, first = FIRST }: { label: string; items: T[]; render: Render<T>; all?: string; allLabel?: string; first?: number }) {
    const go = useGo()
    const [open, setOpen] = useState(false)
    const cut = isCut(items.length, first)
    const showAll = !cut
        ? undefined
        : all
          ? { total: items.length, label: allLabel, ...go(all) }
          : open
            ? { label: 'Show fewer', onSelect: () => setOpen(false) }
            : { total: items.length, label: allLabel, onSelect: () => setOpen(true) }
    return (
        <EntryList aria-label={label} showAll={showAll}>
            {(cut && !open ? items.slice(0, first) : items).map(render)}
        </EntryList>
    )
}

/** Every match, a page of 25 at a time. */
export function PagedGroup<T>({ label, items, render, page, onPage }: { label: string; items: T[]; render: Render<T>; page: number; onPage: (page: number) => void }) {
    if (items.length === 0) return <NothingMatched />
    const pages = pageCount(items.length, PAGE_SIZE)
    const at = Math.min(page, pages)
    return (
        <>
            <EntryList aria-label={label} className="mt-0">{items.slice((at - 1) * PAGE_SIZE, at * PAGE_SIZE).map(render)}</EntryList>
            <Pager page={at} total={items.length} onPage={onPage} />
        </>
    )
}

/** "1–25 of 140" and the two arrows, once there is more than one page. */
export function Pager({ page, total, perPage = PAGE_SIZE, onPage }: { page: number; total: number; perPage?: number; onPage: (page: number) => void }) {
    if (total <= perPage) return null
    return <Pagination compact page={page} pageCount={pageCount(total, perPage)} total={total} perPage={perPage} onPageChange={onPage} className="mt-12 justify-end px-0!" />
}

export const NothingMatched = ({ message = 'Try another word.' }: { message?: ReactNode }) => (
    <EmptyState kind="no-results" title="Nothing matched" message={message} className="border-transparent! py-48!" />
)

/** A page with nothing in it yet: what it is for, and how to start. */
export function PageEmpty(props: ComponentProps<typeof EmptyState>) {
    return (
        <div className="flex flex-1 items-center justify-center p-24">
            <EmptyState {...props} className="border-transparent!" />
        </div>
    )
}

/** A whole group behind one line ("17 tasks"), for what is rarely looked at on a long page. */
export function FoldedGroup({ summary, children }: { summary: string; children: ReactNode }) {
    return (
        <SettingsFold label={summary} className="-my-8">
            <div className="py-8">{children}</div>
        </SettingsFold>
    )
}

/** The foot of a form: what saving does, Cancel and the button. It stays in view while the form scrolls. */
export function FormBar(props: ComponentProps<typeof SaveBar>) {
    return <SaveBar discardLabel="Cancel" className="mt-auto -mb-20 sm:-mb-24" {...props} />
}

/** What removes one thing, in a tight place: an open row, a form's buttons, a side panel. */
export function DeleteButton({ children, onClick, size = 'sm', className }: { children: ReactNode; onClick: () => void; size?: 'sm' | 'md'; className?: string }) {
    return (
        <Button variant="danger" size={size} onClick={onClick} className={className}>
            {children}
        </Button>
    )
}

/** What removes the thing the page is about: the page's last section, with what goes with it. */
export function DeleteSection({ what, children, onClick }: { what: ReactNode; children: ReactNode; onClick: () => void }) {
    return (
        <SettingsSection title="Delete">
            <p className="type-ui-para text-muted">{what}</p>
            <DeleteButton size="md" className="self-start" onClick={onClick}>
                {children}
            </DeleteButton>
        </SettingsSection>
    )
}

/** Who changed what, beside the page: asked for from its "…" menu. */
export function Changes({ open, onClose, title = 'Changes', children }: { open: boolean; onClose: () => void; title?: string; children: ReactNode }) {
    return (
        <SidePanel open={open} title={title} onClose={onClose}>
            {open && children}
        </SidePanel>
    )
}

/** Sections under one another: their rules need nothing between them. */
export const Sections = ({ children }: { children: ReactNode }) => <div className="flex min-w-0 flex-col [&>section:first-child]:pt-8">{children}</div>

export { SettingsSection as Section }
