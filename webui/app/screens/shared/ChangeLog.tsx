import { ActivityItem, LoadMore, Skeleton } from '@vizier/design'
import { useCallback, useEffect, useState, type ReactNode } from 'react'
import { absoluteTime, relativeTime } from '../../lib/format'

type Change = { id: string; actor: string; at: string; text: ReactNode }

/** Who changed what, newest first, a page at a time. `load` must keep its identity between renders. */
export function ChangeLog({ load, empty }: { load: (cursor?: string) => Promise<{ items: Change[]; next?: string | null }>; empty: string }) {
    const [items, setItems] = useState<Change[]>()
    const [next, setNext] = useState<string | null>()
    const [loading, setLoading] = useState(false)
    const [error, setError] = useState<string>()

    const read = useCallback(
        async (cursor?: string) => {
            setLoading(true)
            setError(undefined)
            try {
                const page = await load(cursor)
                setItems((prev) => (cursor && prev ? [...prev, ...page.items] : page.items))
                setNext(page.next)
            } catch (e) {
                setError(e instanceof Error && e.message ? e.message : 'The changes couldn’t be loaded.')
            } finally {
                setLoading(false)
            }
        },
        [load]
    )

    useEffect(() => {
        void read()
    }, [read])

    return (
        <div className="flex flex-col">
            {error && <p role="alert" className="type-small text-failed-text">{error}</p>}
            {!items && !error && <Skeleton variant="lines" lines={3} />}
            {items?.length === 0 && <p className="type-ui-para text-muted">{empty}</p>}
            {items?.map((e) => (
                <ActivityItem key={e.id} actor={e.actor} time={<time dateTime={e.at} title={absoluteTime(e.at)}>{relativeTime(e.at)}</time>} text={e.text} />
            ))}
            {next && <LoadMore label="Load older" loading={loading} onLoad={() => void read(next)} />}
        </div>
    )
}
