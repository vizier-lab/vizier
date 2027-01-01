// Who people are, by account id: their name and face wherever the app shows someone. A username is
// never the key: another account can take it later.
import { useEffect } from 'react'
import { create } from 'zustand'
import { getPeople, PEOPLE_AT_ONCE, type Person } from '../api/endpoints/people'
import { useSession } from './session'

type PeopleStore = {
    /** `null` is an account that no longer exists; absent is one not read yet. */
    known: Record<string, Person | null>
    /** Bumped when this person, or everyone (`''`), may have changed: what else is kept of them is old. */
    changes: Record<string, number>
    /** Reads someone unless they are known. What one screen wants becomes one request. */
    want: (id: string) => void
    /** They changed: read them again, if anything shows them. */
    changed: (id: string) => void
    /** The stream was away and may have missed changes. */
    refreshAll: () => void
    /** One's own entry, at once after saving. */
    put: (person: Person) => void
    reset: () => void
}

/** The latest request for each person, so a slower, older answer is dropped. */
const asked = new Map<string, number>()
let asks = 0
let waiting = new Set<string>()
let timer: ReturnType<typeof setTimeout> | undefined

export const usePeople = create<PeopleStore>()((set, get) => {
    const read = async (ids: string[]) => {
        const ask = ++asks
        for (const id of ids) asked.set(id, ask)
        try {
            const found = new Map((await getPeople(ids)).map((p) => [p.user_id, p]))
            const answered = ids.filter((id) => asked.get(id) === ask)
            set((s) => ({ known: { ...s.known, ...Object.fromEntries(answered.map((id) => [id, found.get(id) ?? null])) } }))
            // Changed on another device: the rail and one's own messages read the session.
            const { user } = useSession.getState()
            const mine = user && answered.includes(user.user_id) && found.get(user.user_id)
            if (mine) useSession.setState({ user: { ...user, name: mine.name, look: mine.look, photo: mine.photo } })
        } catch {
            // Keep who is held, and let the next screen that shows them ask again.
            for (const id of ids) if (asked.get(id) === ask) asked.delete(id)
        }
    }
    const flush = () => {
        timer = undefined
        const ids = [...waiting]
        waiting = new Set()
        for (let i = 0; i < ids.length; i += PEOPLE_AT_ONCE) void read(ids.slice(i, i + PEOPLE_AT_ONCE))
    }
    const queue = (ids: string[]) => {
        if (!ids.length) return
        for (const id of ids) waiting.add(id)
        timer ??= setTimeout(flush, 0)
    }
    const bump = (id: string) => set((s) => ({ changes: { ...s.changes, [id]: (s.changes[id] ?? 0) + 1 } }))

    return {
        known: {},
        changes: {},

        want: (id) => {
            if (!asked.has(id) && !waiting.has(id)) queue([id])
        },

        changed: (id) => {
            bump(id)
            if (asked.has(id)) queue([id])
        },

        refreshAll: () => {
            bump('')
            queue([...asked.keys()])
        },

        put: (person) => {
            asked.set(person.user_id, ++asks)
            set((s) => ({ known: { ...s.known, [person.user_id]: person } }))
            bump(person.user_id)
        },

        reset: () => {
            clearTimeout(timer)
            timer = undefined
            waiting = new Set()
            asked.clear()
            // Not back to nothing: what was kept for the previous person must not look current.
            set((s) => ({ known: {}, changes: { '': (s.changes[''] ?? 0) + 1 } }))
        },
    }
})

// Who people are is the same for everyone, but not what is kept beside it, such as shared agents.
useSession.subscribe((now, before) => {
    if (before.user && now.user?.user_id !== before.user.user_id) usePeople.getState().reset()
})

/** Someone by their account id: `undefined` until read, `null` once their account is gone. */
export function usePerson(id?: string | null): Person | null | undefined {
    const person = usePeople((s) => (id ? s.known[id] : undefined))
    useEffect(() => {
        if (id) usePeople.getState().want(id)
    }, [id])
    return person
}

/** Several at once, for a list. */
export function usePeopleOf(ids: string[]): Record<string, Person | null> {
    const known = usePeople((s) => s.known)
    const key = ids.join()
    useEffect(() => {
        for (const id of key ? key.split(',') : []) usePeople.getState().want(id)
    }, [key])
    return known
}
