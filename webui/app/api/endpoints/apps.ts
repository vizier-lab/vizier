import type { components } from '../schema'
import { api, queryString } from '../client'

/** An agent app (spec 071), as the rail lists it. */
export type AppSummary = components['schemas']['AppSummary']
export type AppDetail = components['schemas']['AppDetail']
export type AppDriver = components['schemas']['AppDriver']
export type AppVersionSummary = components['schemas']['AppVersionSummary']
export type AppFromPage = components['schemas']['AppFromPageRequest']
export type AppUpdate = components['schemas']['UpdateAppRequest']
export type AppQueryResult = components['schemas']['AppQueryResponse']

const base = (appId: string) => `/apps/${encodeURIComponent(appId)}`

/** The channel an app's conversations live on; the server owns the same prefix. */
export const appChannel = (appId: string) => `app__${appId}`

export const listApps = () => api.get<AppSummary[]>('/apps')

export const getApp = (appId: string) => api.get<AppDetail>(base(appId))

/** A new draft, driven by `driver` or by the agent chatted with most recently. */
export const createApp = (driver?: string) => api.post<AppDetail>('/apps', driver ? { driver } : {})

/** Add to rail: a page of a conversation becomes an app. */
export const createAppFromPage = (page: AppFromPage) => api.post<AppDetail>('/apps/from-page', page)

export const updateApp = (appId: string, patch: AppUpdate) => api.patch<AppDetail>(base(appId), patch)

export const deleteApp = (appId: string) => api.delete<string>(base(appId))

/** What a removed app was called; a `404` for an app that is still there, or never was. */
export const removedApp = (appId: string) =>
    api.get<components['schemas']['RemovedAppSummary']>(`${base(appId)}/removed`)

/** Removes a draft nobody sent anything to; any other app is refused. */
export const deleteUnusedDraft = (appId: string) => api.delete<string>(`${base(appId)}?if_draft_unused=1`)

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
