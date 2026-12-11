// The person's rail arrangement, kept on the server. A change shows at once and is saved behind the
// scenes; if the save fails the person is told and the rail shows what the server holds.

import { create } from 'zustand'
import { getRail, putRail } from '../api/endpoints/rail'
import { adoptOldOrder, type Arrangement, type Entry, type Section } from '../lib/rail/arrangement'
import { read } from '../lib/remember'
import { toast } from './toasts'

/** The order the rail kept in this browser before it was saved. Adopted once, then removed (#82). */
const OLD_ORDER_KEY = 'vizier.rail.order'
const SAVE_DELAY_MS = 400

type RailStore = {
    arrangement: Arrangement | null
    /** The first answer is in (or failed): until then the rail would show the default order and jump. */
    loaded: boolean
    /** The folders that are open. A view state: never saved, closed on every load. */
    open: string[]
    load: () => Promise<void>
    /** Show a section's new entries at once and save them soon. */
    apply: (section: Section, entries: Entry[]) => void
    toggleFolder: (id: string) => void
    reset: () => void
}

const dirty = new Set<Section>()
let timer: ReturnType<typeof setTimeout> | undefined
let inflight = false

const forget = () => {
    clearTimeout(timer)
    dirty.clear()
    inflight = false
}

const removeOldOrder = () => {
    try {
        localStorage.removeItem(OLD_ORDER_KEY)
    } catch {
        /* nothing to remove */
    }
}

export const useRail = create<RailStore>()((set, get) => {
    async function flush() {
        if (inflight || dirty.size === 0) return
        inflight = true
        const sections = [...dirty]
        dirty.clear()
        const arrangement = get().arrangement
        const body = Object.fromEntries(sections.map((s) => [s, arrangement?.[s] ?? []]))
        try {
            await putRail(body)
        } catch {
            forget()
            toast.error('Couldn’t save the rail', 'It is back to how it was saved.')
            await get().load()
            return
        }
        inflight = false
        if (dirty.size) void flush()
    }

    return {
        arrangement: null,
        loaded: false,
        open: [],

        load: async () => {
            let saved: Arrangement | null
            try {
                saved = (await getRail()).arrangement ?? null
            } catch {
                set({ loaded: true })
                return
            }
            if (!saved) {
                const old = read<string[]>(OLD_ORDER_KEY, [])
                if (old.length) {
                    saved = adoptOldOrder(old)
                    try {
                        await putRail(saved)
                        removeOldOrder()
                    } catch {
                        // Kept for the next load; this one shows it anyway.
                    }
                }
            }
            // A change made while this was loading is newer than what the server said.
            if (dirty.size || inflight) set({ loaded: true })
            else set({ arrangement: saved, loaded: true })
        },

        apply: (section, entries) => {
            const current = get().arrangement ?? { agents: [], apps: [] }
            set({ arrangement: { ...current, [section]: entries } })
            dirty.add(section)
            clearTimeout(timer)
            timer = setTimeout(() => void flush(), SAVE_DELAY_MS)
        },

        toggleFolder: (id) =>
            set((s) => ({ open: s.open.includes(id) ? s.open.filter((o) => o !== id) : [...s.open, id] })),

        reset: () => {
            forget()
            set({ arrangement: null, loaded: false, open: [] })
        },
    }
})
