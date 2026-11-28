// A draft left before anything was sent to it is discarded (spec 071 Story 1). The server
// decides for good (`?if_draft_unused=1`); this is only when to ask.

/** The app a path is on, if it is an app's: `/apps/<id>` or `/apps/<id>/<topic>`. */
export function appIdOf(pathname: string): string | null {
    const match = /^\/apps\/([^/]+)/.exec(pathname)
    return match ? decodeURIComponent(match[1]) : null
}

/** What was known of the app being left. */
export type LeftApp = {
    draft: boolean
    /** This tab sent something to it, which the server may not have recorded yet. */
    sent: boolean
}

/** Whether moving to `next` should discard the app `previous` was on. */
export function shouldDiscard(previous: string | null, next: string | null, left: LeftApp | undefined): boolean {
    if (!previous || previous === next || !left) return false
    return left.draft && !left.sent
}
