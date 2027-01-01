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
export type InboxOptions = TopicOptions & {
    /** Only these notifications: category names and `failed`, comma-separated. */
    category: string
}

export interface InboxHandle {
    readonly isOpen: boolean
    retryNow(): void
    close(): void
}

/**
 * Where Vizier runs, as the window sees it: `http` in a browser tab, `desktop` in the app with
 * the engine on this computer, `desktop-remote` in the app signed in to a server. Whether the
 * window is the app's is `isDesktop`, a different question.
 */
export type AuthMode = 'http' | 'desktop' | 'desktop-remote'

/** An API version: `major` is the `N` of `/api/vN`, `minor` rises with every addition. */
export type ApiVersion = { major: number; minor: number }

export const formatApiVersion = (v: ApiVersion) => `${v.major}.${v.minor}`

export type AccountStatus = 'ready' | 'starting' | 'signed_out' | 'unreachable' | 'incompatible' | 'certificate_changed' | 'unavailable'

/** One place the app can show: This computer, or a person signed in on a server. */
export type Account = {
    id: string
    kind: 'local' | 'server'
    label: string
    /** `team.example.com`, `home.lan:9999`; null for This computer. */
    host: string | null
    /** `https://team.example.com`; null for This computer. */
    base_url: string | null
    username: string | null
    role: string | null
    status: AccountStatus
    /** A plain sentence for `unavailable` and `incompatible`. */
    reason: string | null
    capabilities: { apps: boolean; features: string[]; version: string } | null
}

export type AccountsView = {
    /** Null on a fresh install: the first-run choice shows. */
    active: string | null
    accounts: Account[]
}

export type Certificate = { sha256: string; subject: string; issuer: string; self_signed: boolean; not_after: string }

/** What an address answered before any credentials were sent. */
export type Probe =
    | { ok: true; base_url: string; version: string; api_version: ApiVersion; insecure_http: boolean; apps: boolean; features: string[] }
    | {
          ok: false
          code: 'unreachable' | 'not_vizier' | 'incompatible_server' | 'certificate_untrusted' | 'certificate_changed'
          message: string
          server_version?: string
          api_version?: ApiVersion
          required?: ApiVersion
          certificate?: Certificate
          old_sha256?: string
      }

/** A refused account command: `{ code, message, detail? }`. */
export type AccountError = { code: string; message: string; detail?: unknown }

export interface DesktopAccounts {
    list(): Promise<AccountsView>
    probe(address: string): Promise<Probe>
    /** Signs in, saves the account and makes it active; the window reloads after. */
    add(a: { baseUrl: string; username: string; password: string; trustSha256?: string; allowInsecureHttp?: boolean }): Promise<Account>
    signIn(id: string, password: string, trustSha256?: string): Promise<Account>
    /** Makes `id` active and answers the page it was last on (null when it already was). */
    switch(id: string): Promise<{ route: string | null }>
    rememberRoute(route: string): void
    signOut(id: string): Promise<void>
    remove(id: string): Promise<void>
    /** The apps on this computer that removing the account would delete. */
    apps(id: string): Promise<string[]>
    rename(id: string, label: string): Promise<void>
    trustForget(id: string): Promise<void>
    certificates(): Promise<{ id: string; host: string; sha256: string }[]>
    /** Sets up This computer and makes it active. */
    setupLocal(): Promise<void>
    onChange(fn: (view: AccountsView) => void): Promise<() => void>
}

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

/** What only a browser the person shares with the agent says. */
export type SharedBrowser = {
    shared?: boolean
    list?: BrowserPage[]
    /** The tab on screen: the person's own. */
    shown?: string
    /** The tab the agent is in, which may be another. */
    agent_tab?: string
    /** The page on screen is scrolled as far down as it goes. */
    end?: boolean
}

/** What the person does with the tabs of a browser they share. */
export type BrowserTabChange = { action: 'open'; url: string; newTab?: boolean } | { action: 'switch' | 'close'; tab: string }

export type BrowserFrame =
    | { kind: 'frame'; mime?: string; jpeg: string; w: number; h: number; at: string; tab?: string }
    | { kind: 'action'; call_id: string; action: string; target?: BrowserTarget | null }
    | ({ kind: 'state'; state: BrowserState; page?: BrowserPage | null; tabs?: number; muted?: boolean } & SharedBrowser)

/** What the person does on the card's page while driving it, or back, forward and reload. */
export type BrowserInput = { kind: string } & Record<string, unknown>

export type BrowserStatus = { open: boolean; state?: BrowserState; page?: BrowserPage | null; tabs?: number; muted?: boolean }

/** The agent's browser, which only the desktop app has. */
export interface DesktopBrowser {
    call(key: BrowserKey, tool: string, args: Record<string, unknown>, callId: string): Promise<BrowserAnswer>
    /** End a running call; one that is over already is no error. */
    cancel(key: BrowserKey, callId: string): Promise<void>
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
    /**
     * The person uses this conversation's browser as their own, beside the agent, with no taking
     * over. `size` is how large the page is shown, in CSS pixels: it is laid out to it.
     */
    share(key: BrowserKey, size?: BrowserViewSize): Promise<void>
    /** Rejects with `code: message`. */
    tab(key: BrowserKey, change: BrowserTabChange): Promise<void>
    /** The account's agents that have browsed here, the latest first. */
    saved(): Promise<SavedBrowser[]>
    forgetSignins(agentId: string): Promise<{ closed: number }>
    /** The words marked on the page; none without a browser. */
    selection(key: BrowserKey): Promise<{ text: string; url: string; title: string } | null>
}

/** An agent's browser as it was left, with what it is signed in to. */
export type SavedBrowser = { agent_id: string; /** Unix milliseconds. */ last_used: number }

/** How far Companion goes, from least to most. */
export type CompanionLevel = 'point' | 'click' | 'borrow'

/** What agents may do on this computer. The app enforces it; the page only shows it. */
export type AgentAccess = {
    browser: boolean
    companion: boolean
    /** Null until the app could ask the account which level its agents had. */
    level: CompanionLevel | null
}

export interface DesktopAgentAccess {
    get(): Promise<AgentAccess>
    /** Answers once what was turned off is over. */
    set(change: Partial<{ browser: boolean; companion: boolean; level: CompanionLevel }>): Promise<AgentAccess>
    onChange(fn: (access: AgentAccess) => void): Promise<() => void>
    /** Brings the main window to its settings page, and puts the island away. */
    openSettings(): Promise<void>
}

/** What remote mode needs of the app; the main window only. */
export interface DesktopRemote {
    /** Who this computer is to the person's other devices. */
    host(): Promise<{ host_id: string; name: string }>
    /** Keep the computer awake, or let it sleep; `reason` says why the system refused. */
    awake(on: boolean): Promise<{ held: boolean; reason?: string }>
    /** How many conversations use this computer, so quitting can ask first. */
    hosting(chats: number): Promise<void>
}

/** What the system lets companion mode do, or why not. */
export type CompanionAbility = { state: 'yes' } | { state: 'needs_permission'; which: CompanionPermission; reason: string } | { state: 'no'; reason: string }

export type CompanionPermission = 'accessibility' | 'screen_recording'

export type CompanionAbilities = {
    read: CompanionAbility
    pictures: CompanionAbility
    /** Marks can be put on the screen. */
    place: CompanionAbility
    /** The person's own mouse and keyboard can be borrowed. */
    borrow: CompanionAbility
    /** The choice of windows can show a small picture of each. */
    previews: boolean
}

/** Something that can be shared. Id 0 is the entire screen. */
export type CompanionChoice = { id: number; title: string; app: string; screen: boolean; shared: boolean }

export type CompanionShared = { id: string; kind: 'window' | 'screen'; title: string; app: string; visible: boolean }

/** What the agent waits for the person to answer. */
export type CompanionQuestion = {
    id: number
    kind: 'control' | 'borrow' | 'sends' | 'deletes' | 'unknown' | 'step'
    /** The kind of action: press, set_text, keys… */
    action: string
    /** What it acts on: the control's name, or the keys. */
    on: string
    window: string
    /** The step, the reason, or the text to be typed. */
    text: string
}

export type CompanionStatus =
    | { open: false; visible: boolean }
    | {
          open: true
          visible: boolean
          agent_id: string
          topic_id: string
          shared: CompanionShared[]
          control: 'none' | 'allowed' | 'refused'
          borrowing: 'none' | 'allowed' | 'refused'
          /** The agent has the person's mouse and keyboard this moment. */
          borrowed_now: boolean
          stopped: boolean
          marks: number
          question: CompanionQuestion | null
          click_and_type: boolean
          borrow_input: boolean
      }

/** Without a conversation: go on with the open one, or ask which agent for a new one. */
export type CompanionWanted = { agent_id?: string | null; topic_id?: string | null }

/** Companion mode: the island over the person's other programs, which only the desktop app has. */
export interface DesktopCompanion {
    status(): Promise<CompanionStatus>
    onChange(fn: (status: CompanionStatus) => void): Promise<() => void>
    open(wanted: CompanionWanted): Promise<void>
    end(): Promise<void>

    // The island's own page only.
    onOpen(fn: () => void): Promise<() => void>
    /** What the island was asked to open, once. */
    wanted(): Promise<CompanionWanted | null>
    /** False while Companion is off. */
    begin(agentId: string, topicId: string, agentName: string): Promise<boolean>
    abilities(): Promise<CompanionAbilities>
    askPermission(which: CompanionPermission): Promise<void>
    choices(): Promise<CompanionChoice[]>
    /** A small picture as a data URL. */
    thumbnail(id: number): Promise<string | null>
    share(ids: number[]): Promise<void>
    unshare(id: string): Promise<void>
    call(key: BrowserKey, tool: string, args: Record<string, unknown>, callId: string): Promise<BrowserAnswer>
    /** Answers once nothing more of that call can happen. The session goes on. */
    cancel(callId: string): Promise<void>
    answer(question: number, yes: boolean): Promise<boolean>
    stop(): Promise<void>
    /**
     * Before each message: what to tell the agent about the session. Null when it is over.
     * `wantsControl`: the person asks for the work to be done, after refusing it before.
     */
    message(wantsControl: boolean): Promise<string[] | null>
    hide(): Promise<void>
    /** Shows the hidden island again, without taking the keyboard. */
    comeBack(): Promise<void>
    size(width: number, height: number): Promise<void>
    /** Brings the main window to this conversation. */
    openChat(): Promise<void>
}

/** The keys that open the companion from any program, as in `lib/shortcuts/keys`. */
export type GlobalShortcut = {
    keys: string | null
    /** Why they don't work: another program has them, or this system lets no app have any. */
    problem: 'taken' | 'unsupported' | null
}

export interface DesktopShortcut {
    get(): Promise<GlobalShortcut>
    /** Null for none. Saved even where they don't work, which the answer says. */
    set(keys: string | null): Promise<GlobalShortcut>
}

/** What a speech model is for: listening (`stt`) or speaking (`tts`). */
export type SpeechKind = 'stt' | 'tts'

/** Why the app refused, in the app's own words for it. */
export type SpeechRefusal =
    | { code: 'no_space'; /** Bytes still to come, and bytes the disk has. */ needed: number; free: number }
    | { code: 'unsupported_model' | 'not_ready' | 'in_use' | 'cancelled' | 'offline' }
    | { code: 'failed'; message: string }

/** One speech model on this computer, as far as it is there. */
export type SpeechStatus = {
    kind: SpeechKind
    name: string
    state: 'missing' | 'downloading' | 'ready' | 'failed'
    /** The size of what was asked about, and how much of it is here. */
    bytes: number
    done: number
    /** A call uses it now, so it can't be deleted. */
    in_use: boolean
    error?: SpeechRefusal
}

/** The speech models of this computer. A refusal is a `SpeechRefusal`. */
export interface DesktopSpeech {
    /** Every model the app supports. */
    list(): Promise<SpeechStatus[]>
    status(kind: SpeechKind, name: string, voice?: string): Promise<SpeechStatus>
    /** Answers once the model is here. A download that runs already is joined. */
    download(kind: SpeechKind, name: string, voice?: string): Promise<SpeechStatus>
    cancel(kind: SpeechKind, name: string): Promise<void>
    remove(kind: SpeechKind, name: string): Promise<void>
    /** Says that a call uses the model. It wears off, so it is repeated while the call runs. */
    keep(kind: SpeechKind, name: string, on: boolean): Promise<void>
    transcribe(name: string, recording: Blob, language?: string): Promise<string>
    /** PCM16 mono at 16 kHz. */
    say(name: string, text: string, voice: string, speed: number): Promise<Int16Array>
    onChange(fn: (status: SpeechStatus) => void): Promise<() => void>
}

export type AppTools = {
    tools: { name: string; category: string; description: string; input_schema: object }[]
    category: { name: string; description: string }
    notes: string[]
}

export type ProjectTools = {
    tools: { name: string; category: string; description: string; input_schema: object; timeout_secs: number }[]
    category: { name: string; description: string }
    notes: string[]
}

/** The folders on this computer that agents work in. Reading them is an ordinary `/projects` request. */
export interface DesktopProjects {
    /** What a project's conversation declares, and what the project is now. */
    tools(projectId: string, topicId: string): Promise<ProjectTools>
    call(call: { projectId: string; topicId: string; callId: string; tool: string; args: Record<string, unknown> }): Promise<unknown>
    /** End a running call; one that is over already is no error. */
    cancel(callId: string): Promise<void>
    /** Where a file of the folder a ticket opens is served, for a frame. */
    frameUrl(ticket: string, path: string): string
    /** Asks for a folder; null where that was called off. */
    pickFolder(): Promise<string | null>
    onChanged(fn: (event: unknown) => void): Promise<() => void>
}

export type AppToolCall = { appId: string; agentId: string; topicId: string; tool: string; args: Record<string, unknown> }

/** A tool's result, with the files it hands to the conversation. */
export type AppToolAnswer = { result: unknown; files: { name: string; content: string }[] }

/** What an app file holds, read without running any of it. */
export type AppFilePreview = {
    name: string
    description: string
    icon: string | null
    /** A `data:` URL. */
    picture: string | null
    tools: { name: string; description: string }[]
    data: { rows: number; files: number; bytes: number } | null
    vizier_version: string
}

/** App files being taken in. Apps live on this computer, so no server is asked. */
export interface DesktopAppFiles {
    /** Hands the file to the app and reads what it holds. */
    inspect(file: Blob, signal?: AbortSignal): Promise<{ id: string; preview: AppFilePreview }>
    /** Adds it as a new app, all or nothing, and answers with that app. */
    add<T>(id: string, driver?: string): Promise<T>
    discard(id: string): Promise<void>
}

export interface DesktopShell {
    appImport: DesktopAppFiles
    projects: DesktopProjects
    browser: DesktopBrowser
    companion: DesktopCompanion
    speech: DesktopSpeech
    agentAccess: DesktopAgentAccess
    remote: DesktopRemote
    shortcut: DesktopShortcut
    accounts: DesktopAccounts
    /** This app's own version, for the first run's status line. */
    appVersion(): Promise<string>
    state(): Promise<DesktopState>
    onState(fn: (s: DesktopState) => void): Promise<() => void>
    onNavigate(fn: (href: string) => void): Promise<() => void>
    /** The tools an app's conversations declare, and what the app is now. */
    appTools(appId: string): Promise<AppTools>
    /** One of those tools, called by the agent of the conversation. */
    appToolCall(call: AppToolCall): Promise<AppToolAnswer>
    /** A base64 PNG of one rectangle of the window, for a test run's picture. */
    appTestPicture(rect: { x: number; y: number; width: number; height: number }): Promise<string>
    /** An app on this computer changed. */
    onAppsChanged(fn: (change: { app_id: string; what: string }) => void): Promise<() => void>
    /** The file the app was opened with, once; `null` when there is none. */
    takeImport(): Promise<File | null>
    onWebAccess(fn: (s: { running: boolean; url?: string; error?: string }) => void): Promise<() => void>
    ready(): Promise<void>
    setupOwner(username: string, password?: string): Promise<void>
    chooseOwner(userId: string): Promise<void>
    openWorkspace(path?: string): Promise<void>
    restart(): Promise<void>
    /** The person asked to quit while other devices use this computer; answer with `quit`. */
    onQuitAsked(fn: () => void): Promise<() => void>
    /** Quit, or not after all. */
    quit(yes: boolean): Promise<void>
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

export type UploadProgress = { sent: number; total: number }
export type UploadInit = { onProgress?: (p: UploadProgress) => void; signal?: AbortSignal }

/** What a cancelled request rejects with, the same from every transport. */
export const aborted = () => new DOMException('Cancelled', 'AbortError')
export const isAborted = (e: unknown) => e instanceof DOMException && e.name === 'AbortError'

/** What became of a save. `folder` is the name of the chosen folder, where it can be known: a
 * browser saves to its downloads and doesn't say. */
export type SaveResult = { status: 'saved'; folder?: string } | { status: 'cancelled' }

export interface Transport {
    readonly authMode: AuthMode
    /**
     * The origin a link meant for a browser starts with: this page's in a browser, the server's
     * for a server account in the app, and empty for the app's own engine (it has no public one).
     */
    readonly origin: string
    request<T>(method: string, path: string, body?: unknown, init?: RequestInit2): Promise<T>
    /** Sends a form with a file. `onProgress` may never be called: not every transport can tell. */
    upload<T>(path: string, form: FormData, init?: UploadInit): Promise<T>
    fetchFile(path: string, init?: { range?: [number, number]; signal?: AbortSignal }): Promise<Response>
    assetUrl(path: string): string
    /** A URL for an iframe that must carry no credential: an agent page's frame ticket.
     * The page's script can read its own URL. */
    frameUrl(path: string): string
    /** A URL for an app's frame: the ticket path from `/apps/{id}/frame-ticket`, a folder whose
     * files the page imports by relative address. It carries no credential. */
    appFrameUrl(path: string): string
    /** With a `body`, the file is asked for with a POST of it. Closing the save dialog or
     * aborting `signal` answers `cancelled`, which is not an error. */
    saveFile(path: string, filename: string, body?: unknown, signal?: AbortSignal): Promise<SaveResult>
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
    setFilesCookie(token)
}

/**
 * The session for pictures and players, which load a file address themselves and can send no
 * header. The server reads this cookie on that route only, and it is sent nowhere else.
 */
export function setFilesCookie(token: string | null) {
    if (typeof document === 'undefined') return
    const secure = location.protocol === 'https:' ? '; Secure' : ''
    // The token says itself when it ends; the cookie only has to outlast it.
    document.cookie = `vizier_files=${token ?? ''}; Path=${API_BASE}/files; SameSite=Strict; Max-Age=${token ? 31536000 : 0}${secure}`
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
