// What both transports share: the error type, the saved token, and how a response becomes a result.

export class ApiError extends Error {
    constructor(
        public status: number,
        public code: string | undefined,
        message: string,
        public data?: unknown
    ) {
        super(message)
    }
}

export type Envelope<T> = { status: number; message?: string | null; data?: T | null; code?: string }

export type ConnectionState = 'connecting' | 'open' | 'reconnecting' | 'offline'

export interface TopicOptions {
    onFrame: (data: unknown) => void
    onState: (state: ConnectionState) => void
    /** Fired on every open; `reopened` is true after a drop, when history must be re-read. */
    onOpen: (reopened: boolean) => void
}

export interface TopicHandle {
    readonly isOpen: boolean
    send(frame: object): boolean
    retryNow(): void
    close(): void
}

/** The inbox stream (`GET /inbox/stream`, `inbox_open`): pushed frames, nothing sent back. */
export type InboxOptions = TopicOptions

export interface InboxHandle {
    readonly isOpen: boolean
    retryNow(): void
    close(): void
}

export type AuthMode = 'http' | 'desktop'

export type DesktopState = {
    state: 'starting' | 'locked' | 'needs_owner' | 'choose_owner' | 'ready' | 'degraded' | 'failed'
    detail?: unknown
}

export type DesktopSettings = {
    close_to_tray: boolean
    web_access: { enabled: boolean; allow_network: boolean; port: number }
    updates: { check_on_start: boolean }
    workspace?: string
    /** The public address people reach this Vizier at. Unset when absent; applies at next start. */
    base_url?: string | null
}

export type UpdateInfo = { available: boolean; version?: string; notes?: string }

/** Where an update install has got to. `total` is absent when the server sends no size. */
export type UpdateProgress = { stage: 'downloading'; downloaded: number; total?: number | null } | { stage: 'installing' } | { stage: 'restarting' }

/** A browser belongs to one conversation of one agent. */
export type BrowserKey = { agentId: string; topicId: string }

export type BrowserPage = { url: string; title: string; tab: string }

/** A picture or download a browser result carries, to be uploaded into the conversation. */
export type BrowserBlob = { name: string; mime: string; base64: string; see: boolean }

/** `error` is `code: message`, for the agent to read. */
export type BrowserAnswer = { ok?: Record<string, unknown>; blobs?: BrowserBlob[]; error?: string }

export type BrowserState = 'working' | 'waiting' | 'driving' | 'idle' | 'closed'

/** Where an action happened, in CSS pixels of the page. */
export type BrowserTarget = { x: number; y: number; w: number; h: number }

/** How large a card draws the page, in device pixels. */
export type BrowserViewSize = { width: number; height: number }

export type BrowserFrame =
    | { kind: 'frame'; mime?: string; jpeg: string; w: number; h: number; at: string }
    | { kind: 'action'; call_id: string; action: string; target?: BrowserTarget | null }
    | { kind: 'state'; state: BrowserState; page?: BrowserPage | null; tabs?: number; muted?: boolean }

/** What the person does on the card's page while driving it, or back, forward and reload. */
export type BrowserInput = { kind: string } & Record<string, unknown>

export type BrowserStatus = { open: boolean; state?: BrowserState; page?: BrowserPage | null; tabs?: number; muted?: boolean }

/** The agent's browser, which only the desktop app has. */
export interface DesktopBrowser {
    call(key: BrowserKey, tool: string, args: Record<string, unknown>, callId: string): Promise<BrowserAnswer>
    status(key: BrowserKey): Promise<BrowserStatus>
    /**
     * Frames of an open browser until `stop`; `watching` is false when there is none. `size` is how
     * large the page is drawn, in device pixels, and `resize` says it changed: the picture is sized to it.
     */
    watch(
        key: BrowserKey,
        onFrame: (frame: BrowserFrame) => void,
        size?: BrowserViewSize,
    ): Promise<{ watching: boolean; stop(): void; resize(size: BrowserViewSize): void }>
    takeOver(key: BrowserKey): Promise<void>
    /** Replay the person's input on the page; only while they drive. */
    input(key: BrowserKey, input: BrowserInput): Promise<void>
    /** The sound of the browser, for whoever has it now. */
    mute(key: BrowserKey, muted: boolean): Promise<void>
    /** Also how a request to take over is declined. */
    handBack(key: BrowserKey): Promise<{ page: BrowserPage | null }>
    close(key: BrowserKey): Promise<void>
    forgetSignins(agentId: string): Promise<{ closed: number }>
}

export interface DesktopShell {
    browser: DesktopBrowser
    state(): Promise<DesktopState>
    onState(fn: (s: DesktopState) => void): Promise<() => void>
    onNavigate(fn: (href: string) => void): Promise<() => void>
    /** The file the app was opened with, once; `null` when there is none. */
    takeImport(): Promise<File | null>
    onWebAccess(fn: (s: { running: boolean; url?: string; error?: string }) => void): Promise<() => void>
    ready(): Promise<void>
    setupOwner(username: string, password?: string): Promise<void>
    chooseOwner(userId: string): Promise<void>
    openWorkspace(path?: string): Promise<void>
    restart(): Promise<void>
    settingsGet(): Promise<DesktopSettings>
    settingsSet(settings: DesktopSettings): Promise<DesktopSettings>
    /** Paint the window frame (the title bar) in this appearance's shell colour. */
    /** `frame` is the scheme's frame colour, for a title bar the OS lets us paint. */
    theme(appearance: 'dark' | 'light', frame?: string): Promise<void>
    updateCheck(): Promise<UpdateInfo>
    onUpdate(fn: (u: UpdateInfo) => void): Promise<() => void>
    /** Downloads, installs and relaunches; resolves without relaunching when there is no update. */
    updateInstall(onProgress?: (p: UpdateProgress) => void): Promise<void>
}

export interface RequestInit2 {
    signal?: AbortSignal
    raw?: boolean
}

export interface Transport {
    authMode: AuthMode
    request<T>(method: string, path: string, body?: unknown, init?: RequestInit2): Promise<T>
    upload<T>(path: string, form: FormData): Promise<T>
    fetchFile(path: string, init?: { range?: [number, number]; signal?: AbortSignal }): Promise<Response>
    assetUrl(path: string): string
    /** A URL for an iframe that must carry no credential: an agent page's frame ticket.
     * The page's script can read its own URL. */
    frameUrl(path: string): string
    /** A URL for an app's frame: the ticket path from `/apps/{id}/frame-ticket`, a folder whose
     * files the page imports by relative address. It carries no credential. */
    appFrameUrl(path: string): string
    saveFile(path: string, filename: string): Promise<void>
    /** Saves text made here, not fetched from a server path. Cancelling a save dialog is not an error. */
    saveText(text: string, filename: string): Promise<void>
    openFile(path: string, filename: string): Promise<void>
    openTopic(t: { agentId: string; channelId: string; topicId: string }, opts: TopicOptions): TopicHandle
    /** One live connection for notifications and setup status; reconnects with the topic backoff. */
    openInbox(opts: InboxOptions): InboxHandle
    notify(n: { title: string; body: string; href: string }): Promise<void>
    desktop?: DesktopShell
}

export const TOKEN_KEY = 'auth_token'

export function getToken(): string | null {
    try {
        return localStorage.getItem(TOKEN_KEY)
    } catch {
        return null
    }
}

export function setToken(token: string | null) {
    try {
        if (token) localStorage.setItem(TOKEN_KEY, token)
        else localStorage.removeItem(TOKEN_KEY)
    } catch {
        /* storage blocked: the session lasts until reload */
    }
}

/**
 * Where a 401 sends the person. `/share/*` is exempt: that page renders its own neutral
 * "sign in" button carrying `returnTo=/share/<id>`, and a hard redirect to a bare `/login` would
 * lose the link they came for. `/connect` comes back after signing in, to the confirmation it was
 * opened for. `/login` itself never redirects to itself.
 */
export function loginRedirectFor(pathname: string): string | null {
    if (pathname === '/login' || pathname.startsWith('/share/')) return null
    if (pathname === '/connect') return `/login?returnTo=${encodeURIComponent(pathname)}`
    return '/login'
}

/** Clears nothing itself: sends the browser to the login page unless the current page handles 401 on its own. */
export function redirectToLogin(pathname: string = location.pathname, assign: (url: string) => void = (u) => location.assign(u)) {
    const to = loginRedirectFor(pathname)
    if (to) assign(to)
}

let onUnauthorized: () => void = () => {
    setToken(null)
    redirectToLogin()
}

/** The session store installs its own handler so a 401 also clears the stored user. */
export function setUnauthorizedHandler(fn: () => void) {
    onUnauthorized = fn
}

/** Turns a status and parsed envelope into the result or the `ApiError`, the same for every transport. */
export function settle<T>(status: number, json: Envelope<T> | undefined | null, path: string, raw?: boolean): T {
    const body = json ?? undefined
    if (status === 401 && path !== '/auth/login') {
        onUnauthorized()
        throw new ApiError(401, 'unauthorized', body?.message ?? 'Signed out')
    }
    if (status < 200 || status >= 300) {
        const data = body?.data as { code?: string } | undefined
        throw new ApiError(status, body?.code ?? data?.code, body?.message ?? `HTTP ${status}`, body?.data)
    }
    return (raw ? (body as unknown as T) : (body?.data as T)) ?? (undefined as T)
}

export const API_BASE = '/api/v1'

/** A path the server returned (`/api/v1/catalogue/logos/x.svg`) or one relative to the API. */
export const relativeToApi = (path: string) => (path.startsWith(`${API_BASE}/`) ? path.slice(API_BASE.length) : path)
