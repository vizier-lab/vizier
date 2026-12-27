import { api, queryString } from '../client'
import type { components } from '../schema'
import type { KindField } from './integrations'

type Schemas = components['schemas']
export type PluginView = Schemas['PluginView']
export type PluginDetail = Omit<Schemas['PluginDetail'], 'settings' | 'fields'> & { settings: Record<string, unknown>; fields: KindField[] }
export type PluginHealth = Schemas['PluginHealth']
export type PluginSource = Schemas['PluginSource']
export type PluginTrait = Schemas['PluginTrait']
export type PluginLimits = Schemas['PluginLimits']
export type HookView = Schemas['HookView']
export type NeededView = Schemas['NeededView']
export type ProgramCheck = Schemas['ProgramCheck']
export type PluginReview = Omit<Schemas['ReviewView'], 'fields'> & { fields: KindField[] }
export type PluginInstall = Omit<Schemas['InstallView'], 'review'> & { review?: PluginReview | null }
export type OutputPart = Schemas['OutputPart']
export type PluginPatch = { enabled?: boolean; settings?: Record<string, unknown>; limits?: PluginLimits; confirm?: string }
/** What a change would do besides what was asked for, from a `needs_confirming` answer. */
export type Consequences = { confirm: string; agents: number; lifts_policy: boolean; turns_off: string[]; goes_on_without: string[] }

const one = (id: string) => `/plugins/${encodeURIComponent(id)}`
const install = (id: string) => `/plugins/installs/${encodeURIComponent(id)}`

export const listPlugins = () => api.get<PluginView[]>('/plugins')
export const getPlugin = (id: string) => api.get<PluginDetail>(one(id))
export const updatePlugin = (id: string, patch: PluginPatch) => api.put<PluginDetail>(one(id), patch)
export const removePlugin = (id: string, confirm?: string) => api.delete<{ id: string }>(`${one(id)}${queryString({ confirm })}`)
export const restartPlugin = (id: string) => api.post<PluginDetail>(`${one(id)}/restart`)
export const goBackPlugin = (id: string) => api.post<PluginDetail>(`${one(id)}/go-back`)
export const pluginOutput = (id: string, after = 0) => api.get<OutputPart>(`${one(id)}/output${queryString({ after })}`)

export const listPluginInstalls = () => api.get<PluginInstall[]>('/plugins/installs')
/** Fetches a package to look at. Nothing of it is run. */
export const startPluginInstall = (body: { source?: PluginSource; update?: string }) => api.post<PluginInstall>('/plugins/installs', body)
export const getPluginInstall = (id: string) => api.get<PluginInstall>(install(id))
export const approvePluginInstall = (id: string, body: { fingerprint: string; settings: Record<string, unknown>; limits?: PluginLimits }) => api.post<PluginInstall>(`${install(id)}/approve`, body)
export const checkPluginInstall = (id: string) => api.post<PluginInstall>(`${install(id)}/check`)
export const cancelPluginInstall = (id: string) => api.post<PluginInstall>(`${install(id)}/cancel`)
export const retryPluginInstall = (id: string) => api.post<PluginInstall>(`${install(id)}/retry`)
export const installOutput = (id: string, after = 0) => api.get<OutputPart>(`${install(id)}/output${queryString({ after })}`)
