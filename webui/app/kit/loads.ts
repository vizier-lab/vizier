// What an app page loads from beside its document: a file that fails to load is
// reported like any other problem, and a worker started from one of those files is made to work.

/** The address of the element a failed load came from, or `null` when the event is not one. */
export function failedLoad(target: EventTarget | null): string | null {
    if (!target || typeof (target as Element).tagName !== 'string') return null
    const element = target as HTMLScriptElement & HTMLLinkElement & HTMLMediaElement & HTMLImageElement
    const url = element.currentSrc || element.src || element.href
    return typeof url === 'string' && url ? url : null
}

export const BLOCK_WAIT_MS = 50

/** Tells a file the page policy blocked from one that failed by itself: a blocked file fails to load
 * too, and is one problem, not two. The browser reports the two in either order, so the caller asks a
 * moment (`BLOCK_WAIT_MS`) after the failed load. */
export function blockedLoads() {
    const blocked = new Set<string>()
    const plain = (url: string) => url.split('#')[0]
    return {
        add: (url: string) => void blocked.add(plain(url)),
        has: (url: string) => blocked.has(plain(url)),
    }
}

/** The folder the frame's document was served from, ending in `/`, or `null` when the document
 * has no folder of its own (a page in a reply). */
export function frameFolder(href: string): string | null {
    try {
        const url = new URL(href)
        if (!url.pathname.endsWith('/')) return null
        url.search = ''
        url.hash = ''
        return url.href
    } catch {
        return null
    }
}

type WorkerClass = new (url: string | URL, options?: WorkerOptions) => Worker

/**
 * A `Worker` constructor for a frame whose origin is opaque: such a document may not start a
 * worker from a URL, even one of its own files, but may from a `blob:` URL. A classic worker
 * under `folder` is started as a blob that imports the file, so `new Worker('physics.js')`
 * works; anything else (another address, a module worker) goes to the browser as it is.
 */
export function folderWorker(Native: WorkerClass, folder: string, makeBlobUrl: (source: string) => string): WorkerClass {
    return class extends Native {
        constructor(url: string | URL, options?: WorkerOptions) {
            const absolute = new URL(String(url), folder).href
            if (options?.type === 'module' || !absolute.startsWith(folder)) {
                super(url, options)
                return
            }
            super(makeBlobUrl(`importScripts(${JSON.stringify(absolute)});`), options)
        }
    }
}
