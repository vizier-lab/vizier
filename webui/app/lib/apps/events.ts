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
