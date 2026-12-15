import { api } from '../client'
import type { components } from '../schema'

/** One kind of integration and whether this install lets agents use it. `mcp` is agents' own servers. */
export type InstallKind = components['schemas']['InstallKind']
export type GlobalServer = Omit<components['schemas']['GlobalServerView'], 'settings'> & { settings: Record<string, unknown> }
export type UsingAgent = components['schemas']['UsingAgent']
export type ServerBody = { name?: string; description?: string; settings?: Record<string, unknown>; enabled?: boolean }

const server = (id: string) => `/install-integrations/servers/${encodeURIComponent(id)}`

export const listInstallKinds = () => api.get<InstallKind[]>('/install-integrations/kinds')
export const setInstallKind = (id: string, on: boolean) => api.put<InstallKind>(`/install-integrations/kinds/${encodeURIComponent(id)}`, { on })
export const listGlobalServers = () => api.get<GlobalServer[]>('/install-integrations/servers')
export const createGlobalServer = (body: ServerBody) => api.post<GlobalServer>('/install-integrations/servers', body)
export const updateGlobalServer = (id: string, body: ServerBody) => api.put<GlobalServer>(server(id), body)
/** `confirm` says the person was told which agents lose it. */
export const deleteGlobalServer = (id: string, confirm: boolean) => api.delete<{ affected_agents: number }>(`${server(id)}${confirm ? '?confirm=true' : ''}`)
