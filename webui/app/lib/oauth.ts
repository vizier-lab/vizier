import type { IntegrationItem, IntegrationState } from '../api/endpoints/integrations'

/** What an OAuth start request answers. */
export type AuthorizeStart = { authorize_url: string; expires_at?: string }

/**
 * Opens a kind's consent page. A blank tab is requested while the click is still a user gesture,
 * then pointed at the returned URL; when a new window cannot be opened (a popup blocker, or the
 * desktop shell refusing `about:blank`) the app falls back to navigating this tab, which the
 * desktop shell intercepts and hands to the system browser.
 */
export async function openAuthorizeWindow(start: () => Promise<AuthorizeStart>): Promise<void> {
    const tab = typeof window !== 'undefined' && typeof window.open === 'function' ? window.open('', '_blank') : null
    try {
        const { authorize_url } = await start()
        if (tab) {
            try {
                tab.opener = null
            } catch {
                // Cross-origin windows may refuse opener changes; navigation still works.
            }
            tab.location.href = authorize_url
        } else if (typeof window !== 'undefined') {
            window.location.href = authorize_url
        }
    } catch (error) {
        try {
            tab?.close()
        } catch {
            // The blank tab is already gone.
        }
        throw error
    }
}

const settled = (state: IntegrationState) => state.state === 'running' || state.state === 'needs_attention'

export type PollOptions = {
    intervalMs?: number
    timeoutMs?: number
    now?: () => number
    wait?: (ms: number) => Promise<void>
    stopped?: () => boolean
}

/**
 * Polls one integration until its status settles as `running` or `needs_attention`, or until the
 * timeout or the caller stops waiting (the dialog closed). Returns the settled item, or undefined.
 */
export async function pollOAuthIntegration(
    load: () => Promise<IntegrationItem | undefined>,
    options: PollOptions = {}
): Promise<IntegrationItem | undefined> {
    const intervalMs = options.intervalMs ?? 2000
    const timeoutMs = options.timeoutMs ?? 300_000
    const now = options.now ?? (() => Date.now())
    const wait = options.wait ?? ((ms: number) => new Promise<void>((resolve) => setTimeout(resolve, ms)))
    const stopped = options.stopped ?? (() => false)
    const deadline = now() + timeoutMs
    while (!stopped()) {
        if (now() >= deadline) return undefined
        const item = await load()
        if (item && settled(item.status)) return item
        if (stopped() || now() >= deadline) return undefined
        await wait(intervalMs)
    }
    return undefined
}
