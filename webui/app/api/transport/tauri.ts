// The desktop transport: every call goes to the in-process engine through Tauri commands.
import { Channel, convertFileSrc, invoke } from '@tauri-apps/api/core'
import { listen } from '@tauri-apps/api/event'
import { sendNotification } from '@tauri-apps/plugin-notification'
import {
    API_BASE,
    relativeToApi,
    settle,
    type BrowserFrame,
    type DesktopBrowser,
    type DesktopShell,
    type DesktopState,
    type Envelope,
    type InboxHandle,
    type InboxOptions,
    type Transport,
    type UpdateInfo,
    type UpdateProgress,
    type TopicHandle,
    type TopicOptions,
} from './common'

// The runtime decides how a custom scheme is served (Chromium: `http://<scheme>.localhost`), and
// `convertFileSrc` knows it, so the base is asked for rather than written down.
const assetBase = () => convertFileSrc('', 'vizier-asset').replace(/\/$/, '')
const appBase = () => convertFileSrc('', 'vizier-app').replace(/\/$/, '')
const encoder = new TextEncoder()

type ApiResult<T> = { status: number; body: Envelope<T> | null }

async function call<T>(method: string, path: string, bytes: Uint8Array | ArrayBuffer | undefined, contentType: string | undefined, raw?: boolean): Promise<T> {
    const headers: Record<string, string> = { 'x-method': method, 'x-path': path }
    if (contentType) {
        headers['content-type'] = contentType
        // `invoke` merges its own octet-stream label with ours; the shell reads this one first.
        headers['x-content-type'] = contentType
    }
    const res = await invoke<ApiResult<T>>('api', bytes ?? new Uint8Array(), { headers })
    return settle<T>(res.status, res.body, path, raw)
}

const tauriBrowser: DesktopBrowser = {
    call: (key, tool, args, callId) => invoke('browser_call', { ...key, tool, args, callId }),
    status: (key) => invoke('browser_status', { ...key }),
    async watch(key, onFrame, size) {
        const frames = new Channel<BrowserFrame>()
        frames.onmessage = onFrame
        const { watching, watch } = await invoke<{ watching: boolean; watch: number | null }>('browser_watch', {
            ...key,
            frames,
            width: size?.width,
            height: size?.height,
        })
        return {
            watching,
            stop() {
                frames.onmessage = () => {}
                if (watch !== null) void invoke('browser_unwatch', { ...key, watch })
            },
            resize(next) {
                if (watch !== null) void invoke('browser_watch_size', { ...key, watch, width: next.width, height: next.height })
            },
        }
    },
    takeOver: async (key) => void (await invoke('browser_take_over', { ...key })),
    input: (key, input) => invoke('browser_input', { ...key, input }),
    handBack: (key) => invoke('browser_hand_back', { ...key }),
    mute: (key, muted) => invoke('browser_mute', { ...key, muted }),
    close: (key) => invoke('browser_close', { ...key }),
    forgetSignins: (agentId) => invoke('browser_forget_signins', { agentId }),
}

export const tauriShell: DesktopShell = {
    browser: tauriBrowser,
    state: () => invoke<DesktopState>('desktop_state'),
    onState: (fn) => listen<DesktopState>('desktop://state', (e) => fn(e.payload)),
    onNavigate: (fn) => listen<{ href: string }>('desktop://navigate', (e) => fn(e.payload.href)),
    async takeImport() {
        const opened = await invoke<{ name: string; bytes: string } | null>('desktop_take_import')
        if (!opened) return null
        const bytes = Uint8Array.from(atob(opened.bytes), (c) => c.charCodeAt(0))
        return new File([bytes], opened.name)
    },
    onWebAccess: (fn) => listen<{ running: boolean; url?: string; error?: string }>('desktop://web-access', (e) => fn(e.payload)),
    ready: () => invoke('desktop_ready'),
    setupOwner: (username, password) => invoke('desktop_setup_owner', { username, password }),
    chooseOwner: (userId) => invoke('desktop_choose_owner', { userId }),
    openWorkspace: (path) => invoke('desktop_open_workspace', { path }),
    restart: () => invoke('runtime_restart'),
    settingsGet: () => invoke('desktop_settings_get'),
    settingsSet: (settings) => invoke('desktop_settings_set', { patch: settings }),
    theme: (appearance, frame) => invoke('desktop_theme', { appearance, frame }),
    onUpdate: (fn) => listen<UpdateInfo>('desktop://update', (e) => fn(e.payload)),
    updateCheck: () => invoke('update_check'),
    updateInstall: (onProgress) => {
        const progress = new Channel<UpdateProgress>()
        if (onProgress) progress.onmessage = onProgress
        return invoke('update_install', { progress })
    },
}

export const tauri: Transport = {
    authMode: 'desktop',
    request: (method, path, body, init) =>
        call(method, path, body === undefined ? undefined : encoder.encode(JSON.stringify(body)), body === undefined ? undefined : 'application/json', init?.raw),
    async upload(path, form) {
        const res = new Response(form)
        return call('POST', path, await res.arrayBuffer(), res.headers.get('content-type') ?? undefined)
    },
    fetchFile(path, init) {
        const headers: Record<string, string> = {}
        if (init?.range) headers.Range = `bytes=${init.range[0]}-${init.range[1]}`
        return fetch(`${assetBase()}${API_BASE}${path}`, { headers, signal: init?.signal })
    },
    assetUrl: (path) => `${assetBase()}${API_BASE}${relativeToApi(path)}`,
    // The asset scheme needs no token in the desktop app, so a frame URL is an asset URL.
    frameUrl: (path) => `${assetBase()}${API_BASE}${relativeToApi(path)}`,
    // An app frame has a scheme of its own, which serves only frame folders, so a page reaches
    // its own files and nothing else of the API.
    appFrameUrl: (path) => `${appBase()}${path.replace(/^\/ui-frames/, '')}`,
    saveFile: (path, filename) => invoke('save_file', { path: `${API_BASE}${path}`, filename }),
    saveText: (text, filename) => invoke('save_text', { text, filename }),
    openFile: (path, filename) => invoke('open_file', { path: `${API_BASE}${path}`, filename }),
    openTopic(t, opts: TopicOptions): TopicHandle {
        let id: number | null = null
        let closed = false
        let everOpened = false
        let unlisten: (() => void) | null = null

        const open = async () => {
            if (closed) return
            opts.onState(everOpened ? 'reconnecting' : 'connecting')
            const frames = new Channel<unknown>()
            frames.onmessage = (frame) => opts.onFrame(frame)
            try {
                const res = await invoke<{ id: number }>('topic_open', { agentId: t.agentId, channelId: t.channelId, topicId: t.topicId, frames })
                if (closed) {
                    void invoke('topic_close', { id: res.id })
                    return
                }
                id = res.id
                const reopened = everOpened
                everOpened = true
                opts.onState('open')
                opts.onOpen(reopened)
            } catch {
                id = null
                opts.onState('offline')
            }
        }

        void open()
        // The engine restarting drops its topics; open again once it is ready.
        void listen<DesktopState>('desktop://state', (e) => {
            if (e.payload.state === 'ready' && everOpened && !closed) {
                id = null
                void open()
            }
        }).then((un) => (closed ? un() : (unlisten = un)))

        return {
            get isOpen() {
                return id !== null
            },
            send(frame) {
                if (id === null) return false
                void invoke('topic_send', { id, frame })
                return true
            },
            retryNow() {
                if (id === null) void open()
            },
            close() {
                closed = true
                unlisten?.()
                if (id !== null) void invoke('topic_close', { id })
                id = null
            },
        }
    },
    openInbox(opts: InboxOptions): InboxHandle {
        let id: number | null = null
        let closed = false
        let everOpened = false
        let unlisten: (() => void) | null = null

        const open = async () => {
            if (closed) return
            opts.onState(everOpened ? 'reconnecting' : 'connecting')
            const frames = new Channel<unknown>()
            frames.onmessage = (frame) => opts.onFrame(frame)
            try {
                const res = await invoke<{ id: number }>('inbox_open', { frames })
                if (closed) {
                    void invoke('inbox_close', { id: res.id })
                    return
                }
                id = res.id
                const reopened = everOpened
                everOpened = true
                opts.onState('open')
                opts.onOpen(reopened)
            } catch {
                id = null
                opts.onState('offline')
            }
        }

        void open()
        // The engine restarting drops its streams; open again once it is ready.
        void listen<DesktopState>('desktop://state', (e) => {
            if (e.payload.state === 'ready' && everOpened && !closed) {
                id = null
                void open()
            }
        }).then((un) => (closed ? un() : (unlisten = un)))

        return {
            get isOpen() {
                return id !== null
            },
            retryNow() {
                if (id === null) void open()
            },
            close() {
                closed = true
                unlisten?.()
                if (id !== null) void invoke('inbox_close', { id })
                id = null
            },
        }
    },
    async notify({ title, body, href }) {
        await invoke('notify', { title, body, href }).catch(() => sendNotification({ title, body }))
    },
    desktop: tauriShell,
}
