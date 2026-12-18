import type { CleanupRun, CleanupSettings, SkipReason } from '../api/endpoints/cleanup'

/** One cleanup as the page edits it: on or off, and the days as typed. */
export type KindDraft = { on: boolean; days: string }
export type CleanupDraft = { conversations: KindDraft; files: KindDraft }
export type Kind = keyof CleanupDraft

/** Filled in where a cleanup is off, so turning it on starts from something sensible. */
export const DEFAULT_DAYS: Record<Kind, number> = { conversations: 90, files: 30 }

export const draftOf = (settings: CleanupSettings): CleanupDraft => ({
    conversations: { on: settings.conversations != null, days: String(settings.conversations ?? DEFAULT_DAYS.conversations) },
    files: { on: settings.files != null, days: String(settings.files ?? DEFAULT_DAYS.files) },
})

/** A whole number of days from 1 to 3650, or null. */
export function validDays(text: string): number | null {
    if (!/^\s*\d+\s*$/.test(text)) return null
    const n = Number(text)
    return n >= 1 && n <= 3650 ? n : null
}

/** The settings a draft stands for; undefined while a period that is on isn't valid. */
export function settingsOf(draft: CleanupDraft): CleanupSettings | undefined {
    const out: CleanupSettings = { conversations: null, files: null }
    for (const kind of ['conversations', 'files'] as const) {
        if (!draft[kind].on) continue
        const days = validDays(draft[kind].days)
        if (days === null) return undefined
        out[kind] = days
    }
    return out
}

/** Whether saving would start this cleanup's countdown again: it is on, with a new period. */
export function restarts(draft: CleanupDraft, saved: CleanupSettings, kind: Kind): boolean {
    return draft[kind].on && validDays(draft[kind].days) !== (saved[kind] ?? null)
}

export function isDirty(draft: CleanupDraft, saved: CleanupSettings): boolean {
    return (['conversations', 'files'] as const).some((k) => draft[k].on !== (saved[k] != null) || restarts(draft, saved, k))
}

/** The day a cleanup first runs when turned on now. */
export function firstRun(days: number, now: Date = new Date()): Date {
    return new Date(now.getTime() + days * 86_400_000)
}

/** "2 February 2027". */
export const day = (at: string | Date) => new Date(at).toLocaleDateString('en-GB', { day: 'numeric', month: 'long', year: 'numeric' })

const SKIPPED: Record<SkipReason, string> = {
    turn_active: 'A reply was still running',
    learning_pending: 'Learning hadn’t run yet',
    worker_running: 'Work was still running',
}

export const skipsOf = (run: CleanupRun) => run.skipped.map((s) => ({ reason: SKIPPED[s.reason], count: s.count }))

/** "Automatic", "Clean up now by ana", "Command line". */
export function triggerOf(run: CleanupRun): string {
    if (run.trigger === 'automatic') return 'Automatic'
    if (run.trigger === 'cli') return 'Command line'
    return run.started_by ? `Clean up now by ${run.started_by}` : 'Clean up now'
}

/**
 * Whether a run list ends where cleanup cut it: the task is older than the conversations period,
 * but its oldest kept run is not.
 */
export function runsWereCleaned(taskSince: string, oldestRun: string | undefined, conversationsDays: number | null | undefined, now: Date = new Date()): boolean {
    if (conversationsDays == null || !oldestRun) return false
    const cutoff = now.getTime() - conversationsDays * 86_400_000
    return new Date(taskSince).getTime() < cutoff && new Date(oldestRun).getTime() >= cutoff
}
