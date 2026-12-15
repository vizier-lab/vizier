const DAYS = ['Sundays', 'Mondays', 'Tuesdays', 'Wednesdays', 'Thursdays', 'Fridays', 'Saturdays']

const clock = (h: string, m: string) => `${h.padStart(2, '0')}:${m.padStart(2, '0')}`
const num = (s: string) => /^\d+$/.test(s)
const WORKDAYS = /^(1-5|mon-fri)$/i

/** croner takes an optional leading seconds field. */
function fields(expression: string): string[] | null {
    const parts = expression.trim().split(/\s+/)
    return parts.length === 6 ? parts.slice(1) : parts.length === 5 ? parts : null
}

/** Whether the expression runs on every day, or on every weekday: a calendar says so once, not on each of them. */
export function dailyKind(expression: string): 'day' | 'weekday' | null {
    const f = fields(expression)
    if (!f || f[2] !== '*' || f[3] !== '*') return null
    return f[4] === '*' ? 'day' : WORKDAYS.test(f[4]) ? 'weekday' : null
}

/** How often, without the hour: "Every weekday", "Every Monday", "Every 6 hours". */
export function cadence(expression: string): string {
    const f = fields(expression)
    if (!f) return 'Custom schedule'
    const [m, h, dom, mon, dow] = f
    if (num(m) && num(h)) {
        const kind = dailyKind(expression)
        if (kind) return kind === 'day' ? 'Every day' : 'Every weekday'
        if (dom === '*' && mon === '*' && num(dow)) return `Every ${(DAYS[Number(dow) % 7] ?? '').slice(0, -1)}`
        if (num(dom) && mon === '*' && dow === '*') return 'Every month'
        if (num(dom) && num(mon) && dow === '*') return 'Every year'
    }
    return describeCron(expression) ?? 'Custom schedule'
}

/**
 * A cron expression in words for the usual shapes ("Daily at 09:00", "Mondays 09:00", "Every 6
 * hours"), or null for anything stranger, which the caller shows as written.
 */
export function describeCron(expression: string): string | null {
    const f = fields(expression)
    if (!f) return null
    const [m, h, dom, mon, dow] = f
    if (dom === '*' && mon === '*') {
        if (num(m) && num(h) && dow === '*') return `Daily at ${clock(h, m)}`
        if (num(m) && num(h) && WORKDAYS.test(dow)) return `Weekdays at ${clock(h, m)}`
        if (num(m) && num(h) && num(dow)) return `${DAYS[Number(dow) % 7] ?? dow} ${clock(h, m)}`
        if (num(m) && /^\*\/\d+$/.test(h) && dow === '*') return `Every ${h.slice(2)} hours`
        if (m === '*' && h === '*' && dow === '*') return 'Every minute'
        if (/^\*\/\d+$/.test(m) && h === '*' && dow === '*') return `Every ${m.slice(2)} minutes`
        if (num(m) && h === '*' && dow === '*') return `Hourly at :${m.padStart(2, '0')}`
    }
    if (num(m) && num(h) && num(dom) && mon === '*' && dow === '*') return `Monthly on day ${dom} at ${clock(h, m)}`
    return null
}
