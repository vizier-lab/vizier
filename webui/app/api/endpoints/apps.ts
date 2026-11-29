import type { components } from '../schema'
import { api, queryString } from '../client'

/** An agent app (spec 071), as the rail lists it. */
export type AppSummary = components['schemas']['AppSummary']
export type AppDetail = components['schemas']['AppDetail']
export type AppDriver = components['schemas']['AppDriver']
export type AppVersionSummary = components['schemas']['AppVersionSummary']
export type AppFromPage = components['schemas']['AppFromPageRequest']
export type NewApp = components['schemas']['CreateAppRequest']
export type AppUpdate = components['schemas']['UpdateAppRequest']
export type AppQueryResult = components['schemas']['AppQueryResponse']

const base = (appId: string) => `/apps/${encodeURIComponent(appId)}`

/** The channel an app's conversations live on; the server owns the same prefix. */
export const appChannel = (appId: string) => `app__${appId}`

export const listApps = () => api.get<AppSummary[]>('/apps')

export const getApp = (appId: string) => api.get<AppDetail>(base(appId))

/** A new draft with its person's name for it, driven by the agent chatted with most recently. */
export const createApp = (app: NewApp) => api.post<AppDetail>('/apps', app)

/** Add to rail: a page of a conversation becomes an app. */
export const createAppFromPage = (page: AppFromPage) => api.post<AppDetail>('/apps/from-page', page)

export const updateApp = (appId: string, patch: AppUpdate) => api.patch<AppDetail>(base(appId), patch)

export const deleteApp = (appId: string) => api.delete<string>(base(appId))

/** What a removed app was called; a `404` for an app that is still there, or never was. */
export const removedApp = (appId: string) =>
    api.get<components['schemas']['RemovedAppSummary']>(`${base(appId)}/removed`)

/** Every agent the person may make the driver, each with what it lacks. */
export const appDrivers = (appId: string) =>
    api.get<components['schemas']['DriverOption'][]>(`${base(appId)}/drivers`)

/** Another driver, or none: the app opens on a new conversation. */
export const setAppDriver = (appId: string, agentId: string | null) =>
    api.put<AppDetail>(`${base(appId)}/driver`, { agent_id: agentId })

export type AppFunctionResult = components['schemas']['AppFunctionResult']

/** One call from the app's page; anything short of an output says why. */
export const callAppFunction = (appId: string, name: string, input: unknown) =>
    api.post<AppFunctionResult>(`${base(appId)}/functions/${encodeURIComponent(name)}/call`, { input })

export type AppFileEntry = components['schemas']['AppFileEntry']

const topicQuery = (topic: string) => queryString({ topic })

/** Send a message from the app's page to its chat, `gestureAt` the person's press or key. */
export const sendAppChat = (appId: string, topic: string, text: string, files: string[], gestureAt: number) =>
    api.post<{ topic: string }>(`${base(appId)}/chat`, { text, files, topic, gesture_at_ms: gestureAt })

export const appFiles = (appId: string, topic: string) => api.get<AppFileEntry[]>(`${base(appId)}/files${topicQuery(topic)}`)

/** A file the page hands over, into the conversation. */
export const uploadAppFile = (appId: string, topic: string, name: string, content: string) =>
    api.post<AppFileEntry>(`${base(appId)}/files`, { name, content, to: 'conversation', topic })

export const appFileContent = (appId: string, fileId: string) =>
    api.get<{ name: string; media_type: string; content: string }>(`${base(appId)}/files/${encodeURIComponent(fileId)}`)

export const moveAppFile = (appId: string, topic: string, fileId: string, op: 'keep' | 'share') =>
    api.post<AppFileEntry>(`${base(appId)}/files/${encodeURIComponent(fileId)}/${op}${topicQuery(topic)}`)

export type AppTable = components['schemas']['TableInfo']

export const appTables = (appId: string) => api.get<AppTable[]>(`${base(appId)}/db/tables`)

/** Where the whole database downloads from. */
export const appDatabasePath = (appId: string) => `${base(appId)}/db/download`

/** Versions newest first. */
export const appVersions = (appId: string, before?: number) =>
    api.get<AppVersionSummary[]>(`${base(appId)}/versions${queryString({ before })}`)

/** Run another version; the app's data stays as it is. */
export const setAppVersion = (appId: string, version: number) =>
    api.post<AppDetail>(`${base(appId)}/current`, { version })

export const appFrameTicket = (appId: string, version?: number) =>
    api.get<{ path: string; expires_at: number }>(`${base(appId)}/frame-ticket${queryString({ version })}`)

/** One query of the app's own database, for its page. No model is involved. */
export const appQuery = (appId: string, sql: string, params: unknown[], mode: 'read' | 'write') =>
    api.post<AppQueryResult>(`${base(appId)}/db/query`, { sql, params, mode })
