// The runtime every agent page starts with.
//
// Inlined by the server into the frame document before the page's own scripts
// (vizier-http/src/ui_frame.rs), so `window.vizier` exists when they run. It talks to the host
// (screens/chat/client/SandboxedPage.tsx) only through `postMessage`: the frame has an opaque
// origin and no other way out. The host enforces every rule that matters (who may send, how
// often, how big the state is); nothing here is trusted.
//
// Messages are `{ vz: 1, type, ... }` both ways; see PROTOCOL below.

import { makeDriver } from './drive'
import { BLOCK_WAIT_MS, blockedLoads, failedLoad, folderWorker, frameFolder } from './loads'
import { makeWorker } from './worker'

export const PROTOCOL = 1

type Problem = {
    kind: 'error' | 'rejection' | 'console' | 'blocked' | 'kit' | 'unresponsive' | 'load'
    message: string
    source: 'page' | 'kit'
    line?: number
    column?: number
    detail?: string
}

type Boot = {
    pageId: string
    version: number
    state: unknown
    /** Present only in an app's frame. */
    app?: { id: string; abilities: string[]; conversation: string; test?: boolean }
}

/** What every page may use. */
export const PAGE_ABILITIES = ['state', 'send', 'files', 'worker'] as const
/** What an app's frame may use besides, when the server offers it. */
export const APP_ABILITIES = ['db', 'chat', 'conversation', 'tools', 'sidebar'] as const

declare global {
    interface Window {
        __vizierBoot?: Boot
        vizier?: unknown
    }
}

/** How often the frame tells the host it is alive (the host reports `unresponsive` without it). */
export const HEARTBEAT_MS = 250
const MAX_TEXT = 500

const clip = (text: unknown) => String(text ?? '').slice(0, MAX_TEXT)

function post(type: string, body: Record<string, unknown> = {}, transfer: Transferable[] = []) {
    try {
        parent.postMessage({ vz: PROTOCOL, type, ...body }, '*', transfer)
    } catch {
        // A value that cannot be cloned; the page gets nothing back for it.
    }
}

/** Report a problem to the host (verification and the error indicator). */
export function report(problem: Problem) {
    post('problem', { problem: { ...problem, message: clip(problem.message), detail: problem.detail && clip(problem.detail) } })
}

function installHooks() {
    const blocked = blockedLoads()
    addEventListener('error', (event) => {
        report({ kind: 'error', message: event.message || String(event.error), source: 'page', line: event.lineno, column: event.colno })
    })
    // A script, stylesheet, image or media file that did not load: its error does not bubble, so
    // it is heard while capturing.
    addEventListener(
        'error',
        (event) => {
            const url = failedLoad(event.target)
            if (!url) return
            setTimeout(() => {
                if (!blocked.has(url)) report({ kind: 'load', message: `Could not load ${url}`, source: 'page' })
            }, BLOCK_WAIT_MS)
        },
        true,
    )
    addEventListener('unhandledrejection', (event) => {
        const reason = event.reason as { message?: string } | undefined
        report({ kind: 'rejection', message: reason?.message ?? String(event.reason), source: 'page' })
    })
    addEventListener('securitypolicyviolation', (event) => {
        blocked.add(event.blockedURI)
        report({
            kind: 'blocked',
            message: `Blocked by the page policy: ${event.violatedDirective}`,
            source: 'page',
            detail: `${event.effectiveDirective} ${event.blockedURI}`,
        })
    })
    const original = console.error.bind(console)
    console.error = (...args: unknown[]) => {
        report({ kind: 'console', message: args.map((a) => (a instanceof Error ? a.message : typeof a === 'string' ? a : safeJson(a))).join(' '), source: 'page' })
        original(...args)
    }
}

function safeJson(value: unknown): string {
    try {
        return JSON.stringify(value)
    } catch {
        return String(value)
    }
}

/** Turn `<script type="text/plain" data-vz-lib>` blocks into blob URLs behind an import map, so
 * `import * as THREE from "three"` works with no network. Runs before the page's modules parse. */
function loadLibraries() {
    const blocks = document.querySelectorAll<HTMLScriptElement>('script[type="text/plain"][data-vz-lib]')
    if (!blocks.length) return
    const imports: Record<string, string> = {}
    for (const block of blocks) {
        const name = block.dataset.vzLib
        if (!name) continue
        imports[name] = URL.createObjectURL(new Blob([block.textContent ?? ''], { type: 'text/javascript' }))
        block.remove()
    }
    const map = document.createElement('script')
    map.type = 'importmap'
    map.textContent = JSON.stringify({ imports })
    document.head.appendChild(map)
}

/** The page's own `<html>` follows the WebUI's theme: the host posts the resolved tokens. */
function applyTheme(tokens: Record<string, string>, dark: boolean) {
    const root = document.documentElement
    for (const [name, value] of Object.entries(tokens)) {
        if (name.startsWith('--')) root.style.setProperty(name, value)
    }
    root.dataset.theme = dark ? 'dark' : 'light'
    root.style.colorScheme = dark ? 'dark' : 'light'
    dispatchEvent(new CustomEvent('vizier:theme', { detail: { dark } }))
}

function install() {
    const boot: Boot = window.__vizierBoot ?? { pageId: '', version: 0, state: null }
    let state: unknown = boot.state ?? null
    const listeners = new Set<(value: unknown) => void>()
    const pending = new Map<number, { resolve: (v: unknown) => void; reject: (e: Error) => void }>()
    let nextId = 1
    const app = boot.app
    const offered = new Set(app?.abilities ?? [])
    let conversation = app?.conversation ?? ''
    const dataListeners = new Set<(tables: string[]) => void>()
    const conversationListeners = new Set<(id: string) => void>()
    const sidebarListeners = new Set<(event: unknown) => void>()

    const ask = (type: string, body: Record<string, unknown>, transfer?: Transferable[]) =>
        new Promise((resolve, reject) => {
            const id = nextId++
            pending.set(id, { resolve, reject })
            post(type, { id, ...body }, transfer)
        })

    let driver: ReturnType<typeof makeDriver> | undefined
    const toolHandlers = new Map<string, (input: unknown) => unknown>()
    const announceTools = () => post('tools.ready', { names: [...toolHandlers.keys()] })

    addEventListener('message', (event: MessageEvent) => {
        if (event.source !== parent) return
        const data = event.data as { vz?: number; type?: string; [key: string]: unknown }
        if (!data || data.vz !== PROTOCOL) return
        switch (data.type) {
            case 'theme':
                applyTheme((data.tokens as Record<string, string>) ?? {}, Boolean(data.dark))
                break
            case 'state':
                state = data.value ?? null
                for (const fn of listeners) fn(state)
                break
            case 'reply': {
                const waiting = pending.get(data.id as number)
                if (!waiting) break
                pending.delete(data.id as number)
                if (data.ok) waiting.resolve(data.value)
                else {
                    const error = new Error(String(data.error ?? 'refused'))
                    // Why it was refused, when the host says: `refused`, `too_large`, `timeout`…
                    if (typeof data.status === 'string') Object.assign(error, { status: data.status })
                    waiting.reject(error)
                }
                break
            }
            case 'tool.call': {
                const handler = toolHandlers.get(String(data.name))
                const id = data.id as number
                if (!handler) {
                    post('tool.result', { id, ok: false, error: 'the page does not handle this tool' })
                    break
                }
                new Promise((resolve) => resolve(handler(data.input))).then(
                    (value) => post('tool.result', { id, ok: true, value: value === undefined ? null : value }),
                    (e: unknown) => post('tool.result', { id, ok: false, error: e instanceof Error ? e.message : String(e) })
                )
                break
            }
            // A test run only: the host has the page read and pressed for the driver.
            case 'drive': {
                if (!app?.test) break
                driver ??= makeDriver()
                const id = data.id as number
                driver.perform(String(data.action), (data.args as Record<string, unknown>) ?? {}).then(
                    (value) => post('drive.result', { id, ok: true, value }),
                    (e: unknown) => post('drive.result', { id, ok: false, error: e instanceof Error ? e.message : String(e) })
                )
                break
            }
            case 'db.changed':
                for (const fn of dataListeners) fn(Array.isArray(data.tables) ? (data.tables as string[]) : [])
                break
            case 'sidebar.event':
                for (const fn of sidebarListeners) fn(data.event)
                break
            case 'conversation':
                if (typeof data.id !== 'string' || data.id === conversation) break
                conversation = data.id
                for (const fn of conversationListeners) fn(conversation)
                break
        }
    })

    const abilities: readonly string[] = [...PAGE_ABILITIES, ...APP_ABILITIES.filter((a) => offered.has(a))]
    const db = offered.has('db')
        ? Object.freeze({
              query: (sql: string, params?: unknown[]) => ask('db.query', { sql: String(sql), params: params ?? [] }),
              exec: (sql: string, params?: unknown[]) => ask('db.exec', { sql: String(sql), params: params ?? [] }),
              onChange(fn: (tables: string[]) => void) {
                  dataListeners.add(fn)
                  return () => dataListeners.delete(fn)
              },
          })
        : undefined
    /** Put a file the person picked, or one the page made, into the open conversation. */
    const upload = (blob: Blob, name?: string) =>
        blob.arrayBuffer().then((bytes) =>
            ask('files.upload', { name: String(name ?? (blob as File).name ?? 'file'), bytes }, [bytes])
        )
    // The app's own files, beside the open conversation's uploads.
    const appFiles = offered.has('db')
        ? {
              upload,
              /** Opens the file picker from the person's press; `null` when they pick nothing. */
              pick: (options?: { accept?: string }) =>
                  new Promise((resolve, reject) => {
                      const input = document.createElement('input')
                      input.type = 'file'
                      if (options?.accept) input.accept = String(options.accept)
                      input.onchange = () => {
                          const file = input.files?.[0]
                          if (file) upload(file).then(resolve, reject)
                          else resolve(null)
                      }
                      input.oncancel = () => resolve(null)
                      input.click()
                  }),
              list: () => ask('files.list', {}),
              keep: (id: string) => ask('files.keep', { file: String(id) }),
              share: (id: string) => ask('files.share', { file: String(id) }),
          }
        : {}
    const chat = offered.has('chat')
        ? Object.freeze({
              /** A message to this app's chat, as the person's: only right after their press or key. */
              send: (text: string, options?: { files?: string[] }) =>
                  ask('chat.send', { text: String(text), files: (options?.files ?? []).map(String) }),
          })
        : undefined
    const tools = offered.has('tools')
        ? Object.freeze({
              /** Answer a tool of the app's manifest while the page is open. */
              handle(name: string, handler: (input: unknown) => unknown) {
                  toolHandlers.set(String(name), handler)
                  announceTools()
                  return () => {
                      if (toolHandlers.get(String(name)) !== handler) return
                      toolHandlers.delete(String(name))
                      announceTools()
                  }
              },
          })
        : undefined
    const sidebar = offered.has('sidebar')
        ? Object.freeze({
              /** What the sidebar holds, all of it each time; `null` takes it away. */
              set(description: unknown) {
                  post('sidebar.set', { value: description ?? null })
              },
              onEvent(fn: (event: unknown) => void) {
                  sidebarListeners.add(fn)
                  return () => sidebarListeners.delete(fn)
              },
          })
        : undefined
    const openConversation = offered.has('conversation')
        ? Object.freeze({
              get id() {
                  return conversation
              },
              onChange(fn: (id: string) => void) {
                  conversationListeners.add(fn)
                  return () => conversationListeners.delete(fn)
              },
          })
        : undefined
    const bridge = Object.freeze({
        version: 1,
        abilities,
        has: (ability: string) => abilities.includes(ability),
        page: Object.freeze({ id: boot.pageId, version: boot.version }),
        state: Object.freeze({
            get: () => state,
            set(value: unknown) {
                state = value
                post('state.set', { value })
            },
            subscribe(fn: (value: unknown) => void) {
                listeners.add(fn)
                return () => listeners.delete(fn)
            },
        }),
        send: (text: string, data?: unknown) => ask('send', { text: String(text), data }).then(() => undefined),
        files: Object.freeze({
            url: (name: string) => ask('files.url', { name: String(name) }) as Promise<string>,
            ...appFiles,
        }),
        worker: makeWorker,
        // Left out of a page in a reply, which sees exactly what it always did.
        ...(db ? { db } : {}),
        ...(chat ? { chat } : {}),
        ...(tools ? { tools } : {}),
        ...(sidebar ? { sidebar } : {}),
        ...(openConversation ? { conversation: openConversation } : {}),
    })
    Object.defineProperty(window, 'vizier', { value: bridge, configurable: false, writable: false })

    installHooks()
    loadLibraries()
    // An app's frame is served from a folder of its own; its files may start workers.
    const folder = app ? frameFolder(location.href) : null
    if (folder && typeof Worker === 'function') {
        window.Worker = folderWorker(Worker, folder, (source) =>
            URL.createObjectURL(new Blob([source], { type: 'text/javascript' })),
        )
    }

    // The host sizes the frame to its content and treats silence as a hang. The observer's first
    // call comes before the body exists, and a hidden tab defers its later ones, so the height is
    // also sent at the document's milestones.
    let lastHeight = -1
    const sendHeight = () => {
        const px = Math.ceil(Math.max(document.documentElement.scrollHeight, document.body?.scrollHeight ?? 0))
        if (px === lastHeight || (px === 0 && !document.body)) return
        lastHeight = px
        post('height', { px })
    }
    new ResizeObserver(sendHeight).observe(document.documentElement)
    addEventListener('DOMContentLoaded', sendHeight)
    addEventListener('load', () => {
        sendHeight()
        setTimeout(sendHeight, 250)
    })
    // Each beat also re-checks the height (sent only when it changed), so a frame always settles on
    // its real size even when an observer callback was deferred or lost.
    setInterval(() => {
        post('heartbeat')
        sendHeight()
    }, HEARTBEAT_MS)
    post('ready', { pageId: boot.pageId, version: boot.version })
    // A script that registered before this said so; say it again for a host that just listened.
    if (toolHandlers.size) announceTools()
}

install()
