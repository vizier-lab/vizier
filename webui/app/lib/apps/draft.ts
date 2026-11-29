/** The app a path is on, if it is an app's: `/apps/<id>` or `/apps/<id>/<topic>`. */
export function appIdOf(pathname: string): string | null {
    const match = /^\/apps\/([^/]+)/.exec(pathname)
    return match ? decodeURIComponent(match[1]) : null
}
