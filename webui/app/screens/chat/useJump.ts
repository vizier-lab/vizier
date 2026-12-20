import { useCallback, useMemo } from 'react'
import { useLocation, useSearchParams } from 'react-router'

/**
 * `?at=<entry>`, where a search result opens a conversation, with the entry's time when the
 * navigation carried it. `onJumped` takes it off the address, so Back does not jump again.
 */
export function useJump() {
    const [search, setSearch] = useSearchParams()
    const uid = search.get('at') ?? undefined
    const time = (useLocation().state as { at?: string } | null)?.at
    const jump = useMemo(() => (uid ? { uid, time } : undefined), [uid, time])
    const onJumped = useCallback(() => {
        setSearch(
            (current) => {
                const next = new URLSearchParams(current)
                next.delete('at')
                return next
            },
            { replace: true }
        )
    }, [setSearch])
    return { jump, onJumped }
}
