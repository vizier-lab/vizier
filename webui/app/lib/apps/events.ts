// What the server says about an app while one of its conversations is open (spec 072,
// contracts/http.md): its data changed, a version was saved, its driver, lock, name or icon
// changed, the count on its tile, or that it was removed.

export type AppEvent =
    | { type: 'data'; appId: string; tables: string[] }
    | { type: 'version'; appId: string; version: number }
    | { type: 'driver'; appId: string; driver: string | null }
    | { type: 'badge'; appId: string; badge: number | null }
    | { type: 'lock'; appId: string; locked: boolean }
    | { type: 'changed'; appId: string }
    | { type: 'removed'; appId: string }

const isObj = (v: unknown): v is Record<string, unknown> => !!v && typeof v === 'object' && !Array.isArray(v)

/** The app event a socket frame carries, if it is one. */
export function parseAppFrame(raw: unknown): AppEvent | null {
    if (!isObj(raw)) return null
    const body = (key: string) => {
        const value = raw[key]
        return isObj(value) && typeof value.app_id === 'string' ? value : null
    }
    let v = body('app_data_changed')
    if (v) {
        const tables = Array.isArray(v.tables) ? v.tables.filter((t): t is string => typeof t === 'string') : []
        return { type: 'data', appId: v.app_id as string, tables }
    }
    v = body('app_version_saved')
    if (v) return { type: 'version', appId: v.app_id as string, version: Number(v.version) || 0 }
    v = body('app_driver_changed')
    if (v) return { type: 'driver', appId: v.app_id as string, driver: typeof v.driver === 'string' ? v.driver : null }
    v = body('app_badge')
    if (v) return { type: 'badge', appId: v.app_id as string, badge: typeof v.badge === 'number' ? v.badge : null }
    v = body('app_lock')
    if (v) return { type: 'lock', appId: v.app_id as string, locked: v.locked === true }
    v = body('app_changed')
    if (v) return { type: 'changed', appId: v.app_id as string }
    v = body('app_removed')
    if (v) return { type: 'removed', appId: v.app_id as string }
    return null
}

type Listener = (tables: string[]) => void

const listeners = new Map<string, Set<Listener>>()

/** Hear which of an app's tables changed; the open frame passes it to its page. */
export function onAppData(appId: string, listener: Listener): () => void {
    const held = listeners.get(appId) ?? new Set<Listener>()
    held.add(listener)
    listeners.set(appId, held)
    return () => {
        held.delete(listener)
        if (held.size === 0) listeners.delete(appId)
    }
}

export function emitAppData(appId: string, tables: string[]) {
    for (const listener of listeners.get(appId) ?? []) listener(tables)
}
