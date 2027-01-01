// The only door to the engine: HTTP in a browser, Tauri commands in the desktop app.
// Chosen once; `transportReady` resolves when the desktop module (loaded lazily) is in place.
import { http } from './http'
import type { Transport } from './common'

export * from './common'

let current: Transport = http

/** True in the desktop app's window. One source of truth for "are we in the desktop app". */
export const isDesktop = typeof window !== 'undefined' && '__TAURI_INTERNALS__' in window

export const transportReady: Promise<void> = isDesktop
    ? import('./tauri').then(async (m) => {
          await m.loadAccounts()
          current = m.tauri
      })
    : Promise.resolve()

/** Delegates to the chosen implementation so importers can hold one stable object. */
export const transport: Transport = {
    get authMode() {
        return current.authMode
    },
    get origin() {
        return current.origin
    },
    get desktop() {
        return current.desktop
    },
    request: (m, p, b, i) => current.request(m, p, b, i),
    upload: (p, f, i) => current.upload(p, f, i),
    fetchFile: (p, i) => current.fetchFile(p, i),
    assetUrl: (p) => current.assetUrl(p),
    frameUrl: (p) => current.frameUrl(p),
    appFrameUrl: (p) => current.appFrameUrl(p),
    saveFile: (p, f, b, s) => current.saveFile(p, f, b, s),
    saveText: (t, f) => current.saveText(t, f),
    openFile: (p, f) => current.openFile(p, f),
    openTopic: (t, o) => current.openTopic(t, o),
    openInbox: (o) => current.openInbox(o),
    notify: (n) => current.notify(n),
}

let cachedTemplate: string | null = null

export async function fetchViewerTemplate(): Promise<string> {
    if (cachedTemplate) return cachedTemplate
    const res = await fetch('/viewer-template.html')
    if (!res.ok) throw new Error(`Failed to load viewer template: ${res.status}`)
    const text = await res.text()
    cachedTemplate = text
    return text
}
