// The desktop transport: every call goes through Tauri commands to the active account's backend,
// the engine on this computer or a server the app is signed in to. The window never holds a token.
import { getVersion } from '@tauri-apps/api/app'
import { Channel, convertFileSrc, invoke } from '@tauri-apps/api/core'
import { listen } from '@tauri-apps/api/event'
import { sendNotification } from '@tauri-apps/plugin-notification'
import { backoffDelay, stateAfterFailures } from './websocket'
import {
    API_BASE,
    aborted,
    relativeToApi,
    settle,
    type BrowserFrame,
    type AccountsView,
    type AgentAccess,
    type AuthMode,
    type AppFilePreview,
    type DesktopAccounts,
    type DesktopAppFiles,
    type DesktopBrowser,
    type DesktopCompanion, type DesktopProjects,
    type DesktopShell,
    type DesktopSpeech,
    type DesktopState,
    type Envelope,
    type SaveResult,
    type SpeechStatus,
    type InboxHandle,
    type InboxOptions,
    type Transport,
    type UpdateInfo,
    type UpdateProgress,
    type TopicHandle,
    type TopicOptions,
    type UploadInit,
    type AppTools, type AppToolAnswer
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

/** How much of a file one call to the shell carries: enough to be quick, little enough to hold. */
const PART = 4 * 1024 * 1024

/** The shell refuses with a sentence, which is what the person is shown. */
const said = <T,>(answer: Promise<T>): Promise<T> =>
    answer.catch((e: unknown) => {
        throw typeof e === 'string' ? new Error(e) : e
    })

const tauriAppFiles: DesktopAppFiles = {
    async inspect(file, signal) {
        const id = await said(invoke<string>('app_file_begin', { size: file.size }))
        try {
            for (let sent = 0; sent < file.size; sent += PART) {
                signal?.throwIfAborted()
                const bytes = await file.slice(sent, sent + PART).arrayBuffer()
                await said(invoke('app_file_part', new Uint8Array(bytes), { headers: { 'x-upload-id': id } }))
            }
            const preview = await said(invoke<AppFilePreview>('app_file_inspect', { id }))
            signal?.throwIfAborted()
            return { id, preview }
        } catch (e) {
            void invoke('app_file_discard', { id })
            throw e
        }
    },
    add: <T,>(id: string, driver?: string) => said(invoke<T>('app_file_add', { id, driver: driver ?? null })),
    discard: (id) => invoke('app_file_discard', { id }),
}

type OneFile = { field: string; file: File; fields: [string, string][] }

/** The form's only file and its text fields; null for a form the shell can't send in parts. */
function oneFile(form: FormData): OneFile | null {
    const fields: [string, string][] = []
    let found: Omit<OneFile, 'fields'> | null = null
    for (const [field, value] of form.entries()) {
        if (typeof value === 'string') fields.push([field, value])
        else if (found) return null
        else found = { field, file: value }
    }
    return found && { ...found, fields }
}

/**
 * Hands the shell a file part by part, so only one part is in memory and `onProgress` follows what
 * the engine has taken.
 */
async function sendInParts<T>(path: string, { field, file, fields }: OneFile, init?: UploadInit): Promise<T> {
    const { signal, onProgress } = init ?? {}
    if (signal?.aborted) throw aborted()
    const id = await invoke<number>('upload_begin', { file: { path, fields, field, filename: file.name, mime: file.type, size: file.size } })
    let cancelled = false
    const cancel = () => {
        cancelled = true
        void invoke('upload_cancel', { id }).catch(() => {})
    }
    signal?.addEventListener('abort', cancel, { once: true })
    if (signal?.aborted) cancel()
    let res: ApiResult<T>
    try {
        for (let sent = 0; sent < file.size && !cancelled; ) {
            const bytes = await file.slice(sent, sent + PART).arrayBuffer()
            if (cancelled) break
            // The request may be answered before the file is all sent; `upload_finish` says how.
            const taken = await invoke('upload_part', new Uint8Array(bytes), { headers: { 'x-upload-id': String(id) } }).then(
                () => true,
                () => false,
            )
            if (!taken) break
            sent += bytes.byteLength
            onProgress?.({ sent, total: file.size })
        }
        if (cancelled) throw aborted()
        res = await invoke<ApiResult<T>>('upload_finish', { id })
        if (cancelled) throw aborted()
    } catch (e) {
        if (cancelled) throw aborted()
        // A file the browser can no longer read ends here with the upload still open.
        cancel()
        throw e
    } finally {
        signal?.removeEventListener('abort', cancel)
    }
    return settle<T>(res.status, res.body, path)
}

const tauriBrowser: DesktopBrowser = {
    call: (key, tool, args, callId) => invoke('browser_call', { ...key, tool, args, callId }),
    cancel: (key, callId) => invoke('browser_cancel', { ...key, callId }),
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
    share: (key, size) => invoke('browser_share', { ...key, width: size?.width, height: size?.height }),
    tab: (key, change) => invoke('browser_tab', { ...key, change }),
    saved: () => invoke('browser_saved'),
    forgetSignins: (agentId) => invoke('browser_forget_signins', { agentId }),
    selection: (key) => invoke('browser_selection', { ...key }),
}

const tauriProjects: DesktopProjects = {
    tools: (projectId, topicId) => invoke('project_tools', { projectId, topicId }),
    call: (call) => invoke('project_tool_call', call),
    cancel: (callId) => invoke('project_tool_cancel', { callId }),
    frameUrl: (ticket, path) => `${convertFileSrc('', 'vizier-project').replace(/\/$/, '')}/${ticket}/${path.split('/').map(encodeURIComponent).join('/')}`,
    pickFolder: () => invoke('project_pick_folder'),
    onChanged: (fn) => listen('projects://changed', (e) => fn(e.payload)),
}

const tauriCompanion: DesktopCompanion = {
    status: () => invoke('companion_status'),
    onChange: (fn) => listen<Parameters<typeof fn>[0]>('companion://changed', (e) => fn(e.payload)),
    open: (wanted) => invoke('companion_open', { wanted }),
    end: () => invoke('companion_end'),
    onOpen: (fn) => listen('companion://open', () => fn()),
    wanted: () => invoke('companion_wanted'),
    begin: (agentId, topicId, agentName) => invoke('companion_begin', { agentId, topicId, agentName }),
    abilities: () => invoke('companion_abilities'),
    askPermission: (which) => invoke('companion_permission', { which }),
    choices: () => invoke('companion_windows'),
    thumbnail: (id) => invoke('companion_thumbnail', { id }),
    share: (ids) => invoke('companion_share', { ids }),
    unshare: (id) => invoke('companion_unshare', { id }),
    call: (key, tool, args, callId) => invoke('companion_call', { ...key, callId, tool, args }),
    cancel: (callId) => invoke('companion_cancel', { callId }),
    answer: (question, yes) => invoke('companion_answer', { question, yes }),
    stop: () => invoke('companion_stop'),
    message: (wantsControl) => invoke('companion_message', { wantsControl }),
    hide: () => invoke('companion_hide'),
    comeBack: () => invoke('companion_return'),
    size: (width, height) => invoke('companion_size', { width, height }),
    openChat: () => invoke('companion_open_chat'),
}

const tauriSpeech: DesktopSpeech = {
    list: () => invoke('speech_models'),
    status: (kind, name, voice) => invoke('speech_status', { kind, name, voice }),
    download: (kind, name, voice) => invoke('speech_download', { kind, name, voice }),
    cancel: (kind, name) => invoke('speech_cancel', { kind, name }),
    remove: (kind, name) => invoke('speech_delete', { kind, name }),
    keep: (kind, name, on) => invoke('speech_keep', { kind, name, on }),
    async transcribe(name, recording, language) {
        const headers: Record<string, string> = { 'x-speech-model': name, 'x-speech-file': 'recording.wav' }
        if (language) headers['x-speech-language'] = language
        return invoke('speech_transcribe', new Uint8Array(await recording.arrayBuffer()), { headers })
    },
    say: async (name, text, voice, speed) => new Int16Array(await invoke<ArrayBuffer>('speech_say', { name, text, voice, speed })),
    onChange: (fn) => listen<SpeechStatus>('desktop://speech', (e) => fn(e.payload)),
}

/** The active account's kind, read before the app renders and kept current by `desktop://accounts`. */
let accounts: AccountsView = { active: null, accounts: [] }

function modeOf(view: AccountsView): AuthMode {
    const active = view.accounts.find((a) => a.id === view.active)
    return active?.kind === 'server' ? 'desktop-remote' : 'desktop'
}

/** Reads the account list once at start, so `authMode` is right on the first render. */
export async function loadAccounts(): Promise<void> {
    try {
        accounts = await invoke<AccountsView>('desktop_accounts')
    } catch {
        /* an older shell without accounts: This computer */
    }
    void listen<AccountsView>('desktop://accounts', (e) => {
        accounts = e.payload
    })
    // The shell switched accounts on its own (a local notification answered from a server).
    void listen<{ route: string | null }>('desktop://reload', (e) => location.replace(e.payload.route || '/'))
}

export const activeAccounts = (): AccountsView => accounts

const tauriAccounts: DesktopAccounts = {
    list: () => invoke('desktop_accounts'),
    probe: (address) => invoke('desktop_account_probe', { address }),
    add: ({ baseUrl, username, password, trustSha256, allowInsecureHttp }) =>
        invoke('desktop_account_add', { baseUrl, username, password, trustSha256, allowInsecureHttp }),
    signIn: (id, password, trustSha256) => invoke('desktop_account_sign_in', { id, password, trustSha256 }),
    switch: (id) => invoke('desktop_account_switch', { id }),
    rememberRoute: (route) => void invoke('desktop_account_remember_route', { route }).catch(() => {}),
    signOut: (id) => invoke('desktop_account_sign_out', { id }),
    remove: (id) => invoke('desktop_account_remove', { id }),
    apps: (id) => invoke<string[]>('desktop_account_apps', { id }),
    rename: (id, label) => invoke('desktop_account_rename', { id, label }),
    trustForget: (id) => invoke('desktop_account_trust_forget', { id }),
    certificates: () => invoke('desktop_account_certificates'),
    setupLocal: () => invoke('desktop_local_setup'),
    onChange: (fn) =>
        listen<AccountsView>('desktop://accounts', (e) => {
            accounts = e.payload
            fn(e.payload)
        }),
}

/** The frame a server stream sends when its socket drops, so the window opens it again. */
export const STREAM_CLOSED = '__stream_closed'

type StreamOpts = Pick<TopicOptions, 'onFrame' | 'onState' | 'onOpen'>

/**
 * One topic or inbox stream through the shell. The engine on this computer drops streams only
 * when it restarts (`desktop://state` says when it is back); a server's drop at any time, so
 * those reopen with the browser socket's backoff.
 */
function openStream(
    opts: StreamOpts,
    openCmd: (frames: Channel<unknown>) => Promise<{ id: number }>,
    closeCmd: (id: number) => void,
    sendCmd?: (id: number, frame: unknown) => void,
) {
    let id: number | null = null
    let closed = false
    let everOpened = false
    let failures = 0
    let timer: ReturnType<typeof setTimeout> | null = null
    let unlisten: (() => void) | null = null

    const retryLater = () => {
        if (closed || modeOf(accounts) !== 'desktop-remote') return
        failures += 1
        opts.onState(stateAfterFailures(failures))
        timer = setTimeout(() => void open(), backoffDelay(failures))
    }

    const open = async () => {
        if (closed) return
        timer = null
        opts.onState(everOpened || failures > 0 ? 'reconnecting' : 'connecting')
        const frames = new Channel<unknown>()
        frames.onmessage = (frame) => {
            if ((frame as Record<string, unknown> | null)?.[STREAM_CLOSED]) {
                id = null
                retryLater()
                return
            }
            opts.onFrame(frame)
        }
        try {
            const res = await openCmd(frames)
            if (closed) {
                closeCmd(res.id)
                return
            }
            id = res.id
            const reopened = everOpened
            everOpened = true
            failures = 0
            opts.onState('open')
            opts.onOpen(reopened)
        } catch {
            id = null
            opts.onState('offline')
            retryLater()
        }
    }

    void open()
    // The engine restarting drops its streams; open again once it is ready.
    void listen<DesktopState>('desktop://state', (e) => {
        if (e.payload.state === 'ready' && everOpened && !closed && modeOf(accounts) === 'desktop') {
            id = null
            void open()
        }
    }).then((un) => (closed ? un() : (unlisten = un)))

    return {
        get isOpen() {
            return id !== null
        },
        send(frame: unknown) {
            if (id === null || !sendCmd) return false
            sendCmd(id, frame)
            return true
        },
        retryNow() {
            if (timer) clearTimeout(timer)
            timer = null
            if (id === null) void open()
        },
        close() {
            closed = true
            if (timer) clearTimeout(timer)
            unlisten?.()
            if (id !== null) closeCmd(id)
            id = null
        },
    }
}

export const tauriShell: DesktopShell = {
    browser: tauriBrowser,
    companion: tauriCompanion,
    speech: tauriSpeech,
    agentAccess: {
        get: () => invoke('agent_access_get'),
        set: (change) => invoke('agent_access_set', { change }),
        onChange: (fn) => listen<AgentAccess>('agent-access://changed', (e) => fn(e.payload)),
        openSettings: () => invoke('agent_access_open_settings'),
    },
    remote: {
        host: () => invoke('remote_host'),
        awake: (on) => invoke('remote_awake', { on }),
        hosting: (chats) => invoke('remote_hosting', { chats }),
    },
    shortcut: {
        get: () => invoke('desktop_shortcut_get'),
        set: (keys) => invoke('desktop_shortcut_set', { keys }),
    },
    accounts: tauriAccounts,
    projects: tauriProjects,
    appImport: tauriAppFiles,
    appVersion: () => getVersion(),
    state: () => invoke<DesktopState>('desktop_state'),
    onState: (fn) => listen<DesktopState>('desktop://state', (e) => fn(e.payload)),
    onNavigate: (fn) => listen<{ href: string }>('desktop://navigate', (e) => fn(e.payload.href)),
    appTools: (appId) => invoke<AppTools>('app_tool_declarations', { appId }),
    appToolCall: (call) => invoke<AppToolAnswer>('app_tool_call', call),
    appTestPicture: (rect) => invoke<string>('app_test_picture', rect),
    onAppsChanged: (fn) => listen<{ app_id: string; what: string }>('apps://changed', (e) => fn(e.payload)),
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
    onQuitAsked: (fn) => listen('desktop://quit-asked', () => fn()),
    quit: (yes) => invoke('desktop_quit', { yes }),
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
    get authMode() {
        return modeOf(accounts)
    },
    get origin() {
        return accounts.accounts.find((a) => a.id === accounts.active)?.base_url ?? ''
    },
    request: (method, path, body, init) =>
        call(method, path, body === undefined ? undefined : encoder.encode(JSON.stringify(body)), body === undefined ? undefined : 'application/json', init?.raw),
    async upload<T>(path: string, form: FormData, init?: UploadInit) {
        const inParts = oneFile(form)
        if (inParts) return sendInParts<T>(path, inParts, init)
        const res = new Response(form)
        const bytes = await res.arrayBuffer()
        if (init?.signal?.aborted) throw aborted()
        const answer = call<T>('POST', path, bytes, res.headers.get('content-type') ?? undefined)
        const { signal } = init ?? {}
        if (!signal) return answer
        return new Promise<T>((resolve, reject) => {
            signal.addEventListener('abort', () => reject(aborted()), { once: true })
            answer.then(resolve, reject)
        })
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
    async saveFile(path, filename, body, signal) {
        if (signal?.aborted) return { status: 'cancelled' }
        const ticket = crypto.randomUUID()
        const cancel = () => void invoke('save_cancel', { ticket })
        signal?.addEventListener('abort', cancel, { once: true })
        try {
            const answer = await invoke<SaveResult | { status: number; body: Envelope<never> | null }>('save_file', {
                path: `${API_BASE}${path}`,
                filename,
                body: body === undefined ? null : JSON.stringify(body),
                ticket,
            })
            // An answer that isn't the file comes back whole, so its code reads as it does in a browser.
            if (typeof answer.status === 'number') settle(answer.status, (answer as { body: Envelope<never> }).body, path)
            return answer as SaveResult
        } finally {
            signal?.removeEventListener('abort', cancel)
        }
    },
    saveText: (text, filename) => invoke('save_text', { text, filename }),
    openFile: (path, filename) => invoke('open_file', { path: `${API_BASE}${path}`, filename }),
    openTopic(t, opts: TopicOptions): TopicHandle {
        return openStream(
            opts,
            (frames) => invoke<{ id: number }>('topic_open', { agentId: t.agentId, channelId: t.channelId, topicId: t.topicId, frames }),
            (id) => void invoke('topic_close', { id }),
            (id, frame) => void invoke('topic_send', { id, frame }),
        )
    },
    openInbox(opts: InboxOptions): InboxHandle {
        const stream = openStream(
            opts,
            (frames) => invoke<{ id: number }>('inbox_open', { category: opts.category, frames }),
            (id) => void invoke('inbox_close', { id }),
        )
        return {
            get isOpen() {
                return stream.isOpen
            },
            retryNow: () => stream.retryNow(),
            close: () => stream.close(),
        }
    },
    async notify({ title, body, href }) {
        await invoke('notify', { title, body, href }).catch(() => sendNotification({ title, body }))
    },
    desktop: tauriShell,
}
