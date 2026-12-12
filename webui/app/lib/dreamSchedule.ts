/** How often the dream cycle runs, in the words Config uses, and the cron expression it is saved as. */
export type DreamWhen = 'night' | 'week' | 'own'

/** `day` is the weekday of a weekly one (0 is Sunday), kept as it was saved. */
export type DreamTimes = { when: DreamWhen; at: string; cron: string; day?: string }

const two = (n: number) => String(n).padStart(2, '0')

/** Reads a saved cron expression: a daily or weekly time when it is one, otherwise its own schedule. */
export function readDreamSchedule(cron: string): DreamTimes {
    const m = /^(\d{1,2}) (\d{1,2}) \* \* (\*|[0-6])$/.exec(cron.trim())
    if (!m) return { when: 'own', at: '03:00', cron }
    const [minute, hour] = [Number(m[1]), Number(m[2])]
    if (minute > 59 || hour > 23) return { when: 'own', at: '03:00', cron }
    return { when: m[3] === '*' ? 'night' : 'week', at: `${two(hour)}:${two(minute)}`, cron, day: m[3] === '*' ? undefined : m[3] }
}

/** The cron expression for a choice: every night or once a week (Sunday unless saved otherwise) at a time, or as typed. */
export function writeDreamSchedule(t: DreamTimes): string {
    if (t.when === 'own') return t.cron
    const [hour, minute] = t.at.split(':').map(Number)
    const h = Number.isFinite(hour) ? hour : 3
    const mi = Number.isFinite(minute) ? minute : 0
    return `${mi} ${h} * * ${t.when === 'night' ? '*' : (t.day ?? '0')}`
}

/** "Every night, 03:00", for the row's summary. */
export function dreamSummary(cron: string): string {
    const t = readDreamSchedule(cron)
    return t.when === 'night' ? `Every night, ${t.at}` : t.when === 'week' ? `Once a week, ${t.at}` : cron
}
