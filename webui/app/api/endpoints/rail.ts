// The signed-in person's rail arrangement: the order of their agent and app tiles, and folders.
import { api } from '../client'
import type { components } from '../schema'

export type RailEntry = components['schemas']['RailEntry']
export type RailArrangement = components['schemas']['RailArrangement']
export type RailResponse = components['schemas']['RailResponse']
export type RailUpdate = components['schemas']['RailUpdate']

/** The saved arrangement, or `arrangement: null` if the person never saved one. */
export const getRail = () => api.get<RailResponse>('/auth/users/me/rail')

/** Replace the sections named; a section left out keeps what is stored. */
export const putRail = (update: RailUpdate) => api.put<{ arrangement: RailArrangement }>('/auth/users/me/rail', update)

/** How the apps are arranged, kept with them on this computer. */
export const getAppRail = () => api.get<RailEntry[] | null>('/apps/rail')

export const putAppRail = (entries: RailEntry[]) => api.put<RailEntry[]>('/apps/rail', entries)
