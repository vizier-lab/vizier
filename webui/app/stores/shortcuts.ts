import { create } from 'zustand'
import { transport, transportReady, type GlobalShortcut } from '../api/transport'
import { ACTIONS, FIXED, actionOf, type ActionId } from '../lib/shortcuts/actions'
import { showKeys } from '../lib/shortcuts/keys'
import { errorText } from '../lib/desktop'
import { read, write } from '../lib/remember'
import { toast } from './toasts'

const KEY = 'vizier.shortcuts'

/** What the person changed: other keys, or null for none. An action left out has the keys it starts with. */
type Changed = Partial<Record<ActionId, string | null>>

/** The one the desktop shell holds, since it works while Vizier isn't in front. */
export const GLOBAL: ActionId = 'open-companion'

type ShortcutsStore = {
    changed: Changed
    /** Why the global shortcut doesn't work, as far as the shell knows. */
    problem: GlobalShortcut['problem']
    /** Reads the global shortcut from the shell. */
    load: () => Promise<void>
    /** Gives an action these keys, or none. Another action that had them is left without. */
    setKeys: (id: ActionId, keys: string | null) => void
    resetAll: () => void
}

/** What was saved, without anything this version doesn't know. */
function saved(): Changed {
    const stored = read<Record<string, unknown> | null>(KEY, null)
    if (!stored || typeof stored !== 'object') return {}
    const known = ACTIONS.filter((a) => a.id !== GLOBAL && (stored[a.id] === null || typeof stored[a.id] === 'string'))
    return Object.fromEntries(known.map((a) => [a.id, stored[a.id]]))
}

export const useShortcuts = create<ShortcutsStore>()((set, get) => {
    const keep = (changed: Changed) => {
        set({ changed })
        const { [GLOBAL]: _, ...own } = changed
        write(KEY, own)
    }
    const fromShell = ({ keys, problem }: GlobalShortcut) => {
        const { [GLOBAL]: _, ...own } = get().changed
        set({ changed: keys ? { ...own, [GLOBAL]: keys } : own, problem })
    }
    const setGlobal = async (keys: string | null) => {
        const shortcut = transport.desktop?.shortcut
        if (!shortcut) return
        try {
            fromShell(await shortcut.set(keys))
        } catch (e) {
            toast.error('The shortcut wasn’t saved', errorText(e, 'Something went wrong.'))
            await get().load()
        }
    }
    return {
        changed: saved(),
        problem: null,
        load: async () => {
            try {
                await transportReady
                const now = await transport.desktop?.shortcut?.get()
                if (now) fromShell(now)
            } catch {
                /* an older shell without a global shortcut */
            }
        },
        setKeys: (id, keys) => {
            const next = { ...get().changed }
            const give = (to: ActionId, what: string | null) => {
                if (what === (actionOf(to).keys ?? null)) delete next[to]
                else next[to] = what
            }
            if (keys) for (const other of ACTIONS) if (other.id !== id && keysOf(other.id, next) === keys) give(other.id, null)
            give(id, keys)
            const globalWas = keysOf(GLOBAL, get().changed)
            const globalIs = keysOf(GLOBAL, next)
            keep(next)
            if (globalIs !== globalWas) {
                set({ problem: null })
                void setGlobal(globalIs ?? null)
            }
        },
        resetAll: () => {
            const hadGlobal = !!keysOf(GLOBAL, get().changed)
            keep({})
            set({ problem: null })
            if (hadGlobal) void setGlobal(null)
        },
    }
})

/** The action's keys now, or undefined without any. */
export function keysOf(id: ActionId, changed: Changed): string | undefined {
    const own = changed[id]
    return (own === undefined ? actionOf(id).keys : own) ?? undefined
}

/** What these keys run. Keys the person chose win over ones an update brought. */
export function actionFor(keys: string, changed: Changed): ActionId | undefined {
    const having = ACTIONS.filter((a) => keysOf(a.id, changed) === keys)
    return (having.find((a) => changed[a.id] !== undefined) ?? having[0])?.id
}

/** What already has these keys: a fixed one can't give them up. */
export function holderOf(keys: string, except: ActionId, changed: Changed, desktop: boolean): { title: string; fixed: boolean } | undefined {
    const fixed = FIXED.find((f) => f.keys === keys)
    if (fixed) return { title: fixed.title, fixed: true }
    const other = ACTIONS.find((a) => a.id !== except && (desktop || !a.desktop) && keysOf(a.id, changed) === keys)
    return other && { title: other.title, fixed: false }
}

/** The action's keys as people read them, for a tooltip or a hint. */
export function useKeys(id: ActionId): string | undefined {
    const keys = useShortcuts((s) => keysOf(id, s.changed))
    return keys && showKeys(keys)
}
