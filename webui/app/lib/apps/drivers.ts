// What the driver picker says about each agent and the app's needs (spec 071 frames D and T).

import type { components } from '../../api/schema'

export type DriverOption = components['schemas']['DriverOption']
export type Report = components['schemas']['Report']
type FormerDriver = components['schemas']['FormerDriver']

const count = (list: unknown, word: string) => {
    const n = Array.isArray(list) ? list.length : 0
    return n ? `${n} ${word}${n === 1 ? '' : 's'}` : null
}

/** Why an app has no driver, and what waits for one (frame E). */
export function noDriverMessage(former: FormerDriver | null | undefined, manifest: unknown): string {
    const why = !former ? '' : former.deleted ? `${former.name} was deleted. ` : `You can no longer use ${former.name}. `
    const held = (manifest ?? {}) as { schedules?: unknown; functions?: unknown }
    const paused = ['its chat', count(held.schedules, 'schedule'), count(held.functions, 'function')].filter(
        (item): item is string => !!item
    )
    const list = paused.length === 1 ? paused[0] : `${paused.slice(0, -1).join(', ')} and ${paused[paused.length - 1]}`
    return `${why}The app and its data still work; ${list} ${paused.length === 1 ? 'is' : 'are'} paused until you choose a driver.`
}

/** A requirement key (`tools:time`, `secret:CAL_TOKEN`, …) as the picker shows it. */
export function requirementLabel(key: string): string {
    const at = key.indexOf(':')
    const kind = key.slice(0, at)
    const name = key.slice(at + 1)
    // A group of built-in tools and a single function read as themselves.
    return kind === 'tools' || kind === 'tool' ? name : `${kind}: ${name}`
}

/** Everything the app needs, as every report lists it between what it meets and lacks. */
export function needLabels(options: DriverOption[]): string[] {
    const keys = new Set<string>()
    for (const { report } of options) {
        for (const key of report.met ?? []) keys.add(key)
        for (const gap of report.gaps) keys.add(gap.requirement)
    }
    return [...keys].sort().map(requirementLabel)
}

/** One line per lacking requirement, saying which it is when the reason does not. */
export function missingLines(report: Report): string[] {
    return report.gaps.map(({ requirement, reason }) =>
        /^(does|can't) /.test(reason) ? `${requirementLabel(requirement)} ${reason}` : reason
    )
}

/** How many of the app's functions this agent could not run. */
export function functionsOff(report: Report): number {
    return new Set(report.gaps.flatMap((gap) => gap.functions ?? [])).size
}

/** Where the first thing it lacks is set up. */
export function setUpPath(agentId: string, report: Report): string {
    const base = `/${encodeURIComponent(agentId)}`
    const gap = report.gaps[0]
    if (!gap || gap.fix.kind === 'model') return `${base}/config`
    if (gap.fix.kind === 'secrets') return `${base}/secrets`
    return `${base}/integrations/${gap.requirement.startsWith('addon:') ? 'addons' : 'mcp'}`
}
