import type { CurrentUser } from '../api/endpoints/auth'

export const WELCOME = '/welcome'

/** Where a new account goes first: the "This is you" step, which then leads to the page asked for. */
export function welcomeFirst(user: CurrentUser | null, at: { pathname: string; search: string; hash: string }): string | null {
    if (!user?.welcome || at.pathname === WELCOME) return null
    return `${WELCOME}?returnTo=${encodeURIComponent(at.pathname + at.search + at.hash)}`
}
