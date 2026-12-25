import { Button, PickRow, type PickItem } from '@vizier/design'
import { FindBar, hit, PagedGroup, type ListView } from '../../shared/Entries'

type Props = { items: PickItem[]; picked: string[]; onPick: (ids: string[], on: boolean) => void; view: ListView }

const matching = (items: PickItem[], q: string) => items.filter((i) => hit(q, i.name, i.id, typeof i.detail === 'string' ? i.detail : null, typeof i.fact === 'string' ? i.fact : null))

/** The one button of a group's page: everything, or everything that matches the search. */
export function PickAll({ items, picked, onPick, view }: Props) {
    const shown = matching(items, view.q).filter((i) => !i.blocked)
    if (shown.length === 0) return null
    const all = shown.every((i) => picked.includes(i.id))
    const which = view.q ? `${shown.length} found` : `all ${shown.length}`
    return <Button onClick={() => onPick(shown.map((i) => i.id), !all)}>{`${all ? 'Leave out' : 'Include'} ${which}`}</Button>
}

/** A long group in full: searched, and 25 to a page. */
export function GroupList({ items, picked, onPick, view, noun }: Props & { noun: string }) {
    const shown = matching(items, view.q)
    return (
        <>
            <FindBar label={`Search these ${noun}`} value={view.q} onValueChange={view.setQ} count={view.q ? shown.length : undefined} />
            <PagedGroup
                label={noun}
                items={shown}
                page={view.page}
                onPage={view.setPage}
                render={(item) => <PickRow key={item.id} item={item} on={picked.includes(item.id)} onPick={(id, on) => onPick([id], on)} />}
            />
        </>
    )
}
