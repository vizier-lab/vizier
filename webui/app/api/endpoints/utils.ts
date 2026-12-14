import { api } from '../client'
import type { components } from '../schema'

/**
 * What this instance can do: apps (the desktop app's only) and the capability names its build
 * has. `features`, `version` and `flavour` are optional because a server from before them sends
 * only `apps`.
 */
export type Capabilities = Pick<components['schemas']['Capabilities'], 'apps'> &
    Partial<Omit<components['schemas']['Capabilities'], 'apps'>>

export const getCapabilities = () => api.get<Capabilities>('/utils/capabilities')
