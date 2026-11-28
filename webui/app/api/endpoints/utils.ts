import { api } from '../client'

/** What this instance can do. Apps (spec 071) are the desktop app's only. */
export type Capabilities = { apps: boolean }

export const getCapabilities = () => api.get<Capabilities>('/utils/capabilities')
