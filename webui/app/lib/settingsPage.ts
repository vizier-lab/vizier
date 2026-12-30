/** Pages that are reached from another one, which stays lit in the sidebar. */
const UNDER: Record<string, string> = { collections: 'providers' }

/** The settings page a path belongs to, by its id in the sidebar. */
export function settingsPageOf(pathname: string): string {
    const page = pathname.split('/')[2] || 'profile'
    return UNDER[page] ?? page
}
