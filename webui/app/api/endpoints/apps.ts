// Agent apps live on the person's own computer: the desktop app answers `/apps` itself, for
// whichever account is active.
import { api, queryString } from '../client'
import { transport } from '../transport'

export type AppDriver = { agent_id: string; name: string }

/** An agent app, as the rail lists it. */
export type AppSummary = {
    id: string
    name: string
    icon: string | null
    /** The person's own picture, a `data:` URL, shown instead of the icon. */
    picture?: string | null
    draft: boolean
    /** The agent driving it, when it has one the person may use. */
    driver: AppDriver | null
    badge: number | null
    locked: boolean
    status: 'ready' | 'no_driver'
    /** Epoch milliseconds. */
    created_at: number
    updated_at: number
}

/** A conversation of the app: an ordinary one, with the agent it is held with. */
export type AppTopic = { agent_id: string; topic_id: string }

export type AppDetail = AppSummary & {
    description: string
    current_version: number
    latest_version: number
    locked_at: number | null
    conversations: {
        topics: AppTopic[]
        /** The driver's latest; empty when it has none yet. */
        last_topic: string
    }
    /** What the page may use through `window.vizier`. */
    abilities: string[]
    /** The running version's manifest. */
    manifest: unknown
    database_bytes: number
}

export type AppVersionSummary = {
    version: number
    /** What the version changed, in the driver's words. */
    summary?: string | null
    base_version: number | null
    size: number
    created_at: number
    /** The version the app runs. */
    current: boolean
}

export type AppDriverOption = { agent_id: string; name: string; current: boolean }

/** A page drawn in a conversation, to put on the rail: its source and its saved state. */
export type AppFromPage = { agent_id: string; html: string; state?: unknown; name?: string; icon?: string; picture?: string }

export type NewApp = { driver?: string; name?: string; icon?: string }

export type AppUpdate = {
    name?: string
    /** Empty takes the icon away, so the app shows its name's first letter. */
    icon?: string
    /** A PNG in base64, shown instead of the icon. */
    picture?: string
    description?: string
    locked?: boolean
    /** The conversation the app reopens on, and `agent_id` whose it is. */
    last_topic?: string
    agent_id?: string
}

export type AppQueryResult = { columns: string[]; rows: unknown[][]; changes?: number }

export type AppFileEntry = { id: string; name: string; media_type: string; size: number; scope: 'app' | 'conversation' }

export type AppTable = { name: string; rows: number }

/** The channel app conversations had when apps ran in the engine; stored ones keep it. */
export const appChannel = (appId: string) => `app__${appId}`

const base = (appId: string) => `/apps/${encodeURIComponent(appId)}`

export const listApps = () => api.get<AppSummary[]>('/apps')

export const getApp = (appId: string) => api.get<AppDetail>(base(appId))

/** A new draft with its person's name for it. */
export const createApp = (app: NewApp) => api.post<AppDetail>('/apps', app)

/** Add to rail: a page of a conversation becomes an app. */
export const createAppFromPage = (page: AppFromPage) => api.post<AppDetail>('/apps/from-page', page)

export const updateApp = (appId: string, patch: AppUpdate) => api.patch<AppDetail>(base(appId), patch)

export const deleteApp = (appId: string) => api.delete<string>(base(appId))

/** What a removed app was called; a `404` for an app that is still there, or never was. */
export const removedApp = (appId: string) => api.get<{ name: string }>(`${base(appId)}/removed`)

export const appDrivers = (appId: string) => api.get<AppDriverOption[]>(`${base(appId)}/drivers`)

/** Another driver, or none: the app opens on that agent's conversation. */
export const setAppDriver = (appId: string, agentId: string | null) =>
    api.put<AppDetail>(`${base(appId)}/driver`, { agent_id: agentId })

export const saveAppState = (appId: string, value: unknown) => api.put<{ seq: number }>(`${base(appId)}/state`, { value })

/** The app's own files. */
export const appFiles = (appId: string) => api.get<AppFileEntry[]>(`${base(appId)}/files`)

export const addAppFile = (appId: string, name: string, content: string, origin: 'upload' | 'conversation') =>
    api.post<AppFileEntry>(`${base(appId)}/files`, { name, content, origin })

export const appFileContent = (appId: string, fileId: string) =>
    api.get<{ name: string; media_type: string; content: string }>(`${base(appId)}/files/${encodeURIComponent(fileId)}`)

export const appTables = (appId: string) => api.get<AppTable[]>(`${base(appId)}/db/tables`)

export type AppExportSummary = { filename: string; rows: number; files: number; bytes_without_data: number; bytes_with_data: number }

export const appExportSummary = (appId: string) => api.get<AppExportSummary>(`${base(appId)}/export/summary`)

/** Through the system's save dialog, as the app's own file. */
export const saveAppExport = (appId: string, filename: string, data: boolean, signal?: AbortSignal) =>
    transport.saveFile(`${base(appId)}/export?data=${data ? 1 : 0}`, filename, undefined, signal)

/** Where the whole database downloads from. */
export const appDatabasePath = (appId: string) => `${base(appId)}/db/download`

/** Versions newest first. */
export const appVersions = (appId: string, before?: number) =>
    api.get<AppVersionSummary[]>(`${base(appId)}/versions${queryString({ before })}`)

/** Run another version; the app's data stays as it is. */
export const setAppVersion = (appId: string, version: number) => api.post<AppDetail>(`${base(appId)}/current`, { version })

export const appFrameTicket = (appId: string, version?: number) =>
    api.get<{ path: string }>(`${base(appId)}/frame-ticket${queryString({ version })}`)

/** One query of the app's own database, for its page. No model is involved. */
export const appQuery = (appId: string, sql: string, params: unknown[], mode: 'read' | 'write') =>
    api.post<AppQueryResult>(`${base(appId)}/db/query`, { sql, params, mode })

/** A test run: the staged change, or the latest version, over a copy of the data. */
export type AppTest = { path: string; version: number; staged: boolean }

export const startAppTest = (appId: string) => api.post<AppTest>(`${base(appId)}/test`, {})
export const stopAppTest = (appId: string) => api.delete<null>(`${base(appId)}/test`)
export const appTestQuery = (appId: string, sql: string, params: unknown[], mode: 'read' | 'write') =>
    api.post<AppQueryResult>(`${base(appId)}/test/db/query`, { sql, params, mode })

export const duplicateApp = (appId: string, name: string, data: boolean) => api.post<AppDetail>(`${base(appId)}/duplicate`, { name, data })
