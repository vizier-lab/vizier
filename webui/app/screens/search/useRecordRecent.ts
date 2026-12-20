import { useEffect } from 'react'
import { useSession } from '../../stores/session'
import { recordRecent, type RecentPlace } from './recent'

/** Records the place on screen among the person's recent ones, once its title is known. */
export function useRecordRecent(place: Omit<RecentPlace, 'at'> | null) {
    const userId = useSession((s) => s.user?.user_id)
    const { href, title, kind, agentId, place: where } = place ?? {}
    useEffect(() => {
        if (userId && href && title && kind) recordRecent(userId, { href, title, kind, agentId, place: where })
    }, [userId, href, title, kind, agentId, where])
}
