import type { Look } from '@vizier/design'
import { api } from '../client'
import type { AgentProfile } from '@vizier/design'

/** A person as anyone signed in sees them. */
export type Person = {
    user_id: string
    username: string
    /** The display name, or the username without one. */
    name: string
    role_name?: string | null
    bio?: string | null
    /** The saved drawn face; absent for the one drawn from the id. */
    look?: Look | null
    /** The address of the photo shown instead. */
    photo?: string | null
}

export type SharedAgent = { agent_id: string; name: string; avatar_url?: string | null; profile?: AgentProfile | null }
export type PersonCard = { person: Person; agents: { total: number; recent: SharedAgent[] } }

/** How many people one request may ask for. */
export const PEOPLE_AT_ONCE = 100

/** Those of `ids` who exist; the rest are left out of the answer. */
export const getPeople = (ids: string[]) => api.get<Person[]>(`/people?ids=${ids.map(encodeURIComponent).join(',')}`)

export const getPersonCard = (id: string) => api.get<PersonCard>(`/people/${encodeURIComponent(id)}/card`)
