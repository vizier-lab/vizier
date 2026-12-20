import { read, write } from '../../lib/remember'

/** How many places are kept, and how many the empty search lists. */
const KEPT = 10
export const SHOWN = 3

export type RecentKind = 'chat' | 'memory' | 'artifact' | 'page'

/** A place the person opened, as the empty search lists it. */
export type RecentPlace = {
    href: string
    title: string
    kind: RecentKind
    agentId?: string
    /** A page's place, e.g. "Settings". */
    place?: string
    /** When it was last opened, in epoch milliseconds. */
    at: number
}

const key = (userId: string) => `vz.search.recent.${userId}`

export const recentPlaces = (userId: string) => read<RecentPlace[]>(key(userId), [])

export function recordRecent(userId: string, place: Omit<RecentPlace, 'at'>, at = Date.now()) {
    const rest = recentPlaces(userId).filter((p) => p.href !== place.href)
    write(key(userId), [{ ...place, at }, ...rest].slice(0, KEPT))
}

export function clearRecent(userId: string) {
    try {
        localStorage.removeItem(key(userId))
    } catch {
        /* nothing was kept */
    }
}

/** When the person last opened anything of an agent's. */
export const lastUsed = (places: RecentPlace[], agentId: string) => places.find((p) => p.agentId === agentId)?.at
