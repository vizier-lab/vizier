import type { SessionFileRecord, Turn } from '../api/frames'

/** A trail's identity: its first step's id, which it keeps from the moment it starts. */
export const trailKey = (events: { id: string }[]) => events[0]?.id

/**
 * The files the agent saved while it worked, by the stretch of work that saved them.
 *
 * Nothing ties a saved file to the call that made it, so it goes by time: to the last trail that had
 * started when the file was last saved. A file a person sent arrived with their message
 * (`history_uid`), so it is not shown here. A file the reply also hands over stays here too: the
 * strip is everything the work made, the reply is what the agent chose to give.
 */
export function filesByTrail(turns: Turn[], files: SessionFileRecord[]): Map<string, SessionFileRecord[]> {
    const out = new Map<string, SessionFileRecord[]>()
    const trails = turns
        .flatMap((t) => t.blocks)
        .flatMap((b) => {
            if (b.kind !== 'trail') return []
            const key = trailKey(b.events)
            const at = b.startedAt ? Date.parse(b.startedAt) : NaN
            return key && Number.isFinite(at) ? [{ key, at }] : []
        })
        .sort((a, b) => a.at - b.at)
    if (trails.length === 0) return out
    const made = files
        .filter((f) => !f.history_uid)
        .sort((a, b) => Date.parse(a.added_at) - Date.parse(b.added_at))
    for (const f of made) {
        const at = Date.parse(f.added_at)
        let home: string | undefined
        for (const t of trails) {
            if (t.at > at) break
            home = t.key
        }
        // Saved before the first trail on screen: its work is in history not loaded yet.
        if (!home) continue
        const list = out.get(home) ?? []
        list.push(f)
        out.set(home, list)
    }
    return out
}
