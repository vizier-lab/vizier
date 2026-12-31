import { api } from '../client'
import type { components } from '../schema'

/** One kind of integration and whether this install lets agents use it. `mcp` is agents' own servers. */
export type InstallKind = components['schemas']['InstallKind']
export type GlobalServer = Omit<components['schemas']['GlobalServerView'], 'settings'> & { settings: Record<string, unknown> }
export type HeldSetting = { hold: 'default' | 'locked'; value: unknown }
export type PolicyRule = { availability?: 'available' | 'default' | 'required'; settings?: Record<string, HeldSetting> }
/** Which agents have an addon or a global server without setting it up, and with which settings. */
export type ConnectionPolicy = { all: PolicyRule; chosen: PolicyRule & { agents?: string[] } }
export type PolicyCheck = components['schemas']['PolicyCheck']
export type PolicySubject = { kind: 'addon' | 'server'; id: string }
export type UsingAgent = components['schemas']['UsingAgent']
export type ServerBody = { name?: string; description?: string; settings?: Record<string, unknown>; enabled?: boolean }

const server = (id: string) => `/install-integrations/servers/${encodeURIComponent(id)}`

const policy = ({ kind, id }: PolicySubject) => `/install-integrations/policies/${kind}/${encodeURIComponent(id)}`

export const getPolicy = (subject: PolicySubject) => api.get<ConnectionPolicy>(policy(subject))
export const setPolicy = (subject: PolicySubject, { all, chosen }: ConnectionPolicy) => api.put<ConnectionPolicy>(policy(subject), { all, chosen })
/** What saving it would do. Nothing is changed. */
export const checkPolicy = (subject: PolicySubject, { all, chosen }: ConnectionPolicy) => api.post<PolicyCheck>(`${policy(subject)}/check`, { all, chosen })
export const listInstallKinds = () => api.get<InstallKind[]>('/install-integrations/kinds')
export const setInstallKind = (id: string, on: boolean) => api.put<InstallKind>(`/install-integrations/kinds/${encodeURIComponent(id)}`, { on })
export const listGlobalServers = () => api.get<GlobalServer[]>('/install-integrations/servers')
export const createGlobalServer = (body: ServerBody) => api.post<GlobalServer>('/install-integrations/servers', body)
export const updateGlobalServer = (id: string, body: ServerBody) => api.put<GlobalServer>(server(id), body)
/** `confirm` says the person was told which agents lose it. */
export const deleteGlobalServer = (id: string, confirm: boolean) => api.delete<{ affected_agents: number }>(`${server(id)}${confirm ? '?confirm=true' : ''}`)
