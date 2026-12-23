import { api } from '../client'
import type { components } from '../schema'

/** What this instance's build has. All optional: an older server sends less. */
export type Capabilities = Partial<components['schemas']['Capabilities']>

export const getCapabilities = () => api.get<Capabilities>('/utils/capabilities')
