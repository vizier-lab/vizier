import type { SessionFileRecord, TrailEvent, Turn } from '../api/frames'

/** A trail's identity: its first step's id, which it keeps from the moment it starts. */
export const trailKey = (events: { id: string }[]) => events[0]?.id

/** Whether the turn's reply hands this saved file over, so it is already on screen as a delivery. */
function handedOver(turn: Turn) {
    const ids = new Set<string>()
    const names = new Set<string>()
    for (const a of turn.outcome?.content.Response?.attachments ?? []) {
        const c = a.content as { local?: string; artifact?: { available?: boolean } }
        // A conversation's file is named by its id. An artifact is a copy with an id of its own,
        // so only its name ties it to the file it was made from.
        if (c.local) ids.add(c.local.slice(c.local.lastIndexOf('/') + 1))
        else if (c.artifact && c.artifact.available !== false) names.add(a.filename)
    }
    return (f: SessionFileRecord) => ids.has(f.file_id) || names.has(f.filename)
}

/**
 * The files the agent saved while it worked, by the stretch of work that saved them, newest first.
 *
 * Nothing ties a saved file to the call that made it, so it goes by time: to the last trail that had
 * started when the file was last saved. A file a person sent arrived with their message
 * (`history_uid`), so it is not shown here, and neither is one the same turn's reply hands over.
 */
export function filesByTrail(turns: Turn[], files: SessionFileRecord[]): Map<string, SessionFileRecord[]> {
    const out = new Map<string, SessionFileRecord[]>()
    const trails = turns
        .flatMap((turn) => {
            const handed = handedOver(turn)
            return turn.blocks.flatMap((b) => {
                if (b.kind !== 'trail') return []
                const key = trailKey(b.events)
                const at = b.startedAt ? Date.parse(b.startedAt) : NaN
                return key && Number.isFinite(at) ? [{ key, at, handed }] : []
            })
        })
        .sort((a, b) => a.at - b.at)
    if (trails.length === 0) return out
    const made = files
        .filter((f) => !f.history_uid)
        .sort((a, b) => Date.parse(b.added_at) - Date.parse(a.added_at))
    for (const f of made) {
        const at = Date.parse(f.added_at)
        let home: (typeof trails)[number] | undefined
        for (const t of trails) {
            if (t.at > at) break
            home = t
        }
        // Saved before the first trail on screen: its work is in history not loaded yet.
        if (!home || home.handed(f)) continue
        const list = out.get(home.key) ?? []
        list.push(f)
        out.set(home.key, list)
    }
    return out
}

/** The script's own calls that draw, leaving out what a comment says. */
const drawCalls = (code: string) => (code.replace(/^\s*#.*$/gm, '').match(/\bimage_generate\s*\(/g) ?? []).length

/**
 * How many pictures a live stretch of work is still drawing.
 *
 * What a script calls is not streamed, only the script and, when it ends, its report. So this reads
 * the running script: one picture for each place it calls `image_generate`, less the pictures saved
 * since it started. A call it never reaches counts until the script ends.
 */
export function drawingIn(events: TrailEvent[], saved: SessionFileRecord[] = []): number {
    let left = 0
    for (const e of events) {
        if (e.kind !== 'python' || e.report || e.stopped || e.detachedId || !e.code) continue
        const calls = drawCalls(e.code)
        if (!calls) continue
        const from = e.at ? Date.parse(e.at) : NaN
        const drawn = saved.filter((f) => f.mime_type.startsWith('image/') && !(Date.parse(f.added_at) < from)).length
        left += Math.max(0, calls - drawn)
    }
    return left
}
