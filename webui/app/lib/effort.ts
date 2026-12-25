import type { EffortLevel } from '@vizier/design'

/** How hard a model thinks, lowest first. `on` is for a model that has only a switch. */
export const EFFORTS = ['off', 'on', 'minimal', 'low', 'medium', 'high', 'xhigh', 'max'] as const
export type Effort = (typeof EFFORTS)[number]

const LABEL: Record<Effort, string> = {
    off: 'Off',
    on: 'On',
    minimal: 'Minimal',
    low: 'Low',
    medium: 'Medium',
    high: 'High',
    xhigh: 'XHigh',
    max: 'Max',
}

export const isEffort = (value: unknown): value is Effort => EFFORTS.includes(value as Effort)
export const effortLabel = (effort: Effort) => LABEL[effort]
export const effortLevels = (offered: Effort[]): EffortLevel[] => offered.map((value) => ({ value, label: LABEL[value] }))

/**
 * What a chosen effort becomes on a model that offers `offered`, as the server decides it: the
 * nearest lower level, else the lowest. Nothing leaves the model at its own default.
 */
export function fitEffort(chosen: Effort | null | undefined, offered: Effort[]): Effort | undefined {
    if (!chosen) return undefined
    if (offered.includes(chosen)) return chosen
    if (chosen === 'on') return undefined
    const levels = offered.filter((e) => e !== 'off' && e !== 'on').sort((a, b) => EFFORTS.indexOf(a) - EFFORTS.indexOf(b))
    if (chosen === 'off') return levels[0]
    const lower = levels.filter((e) => EFFORTS.indexOf(e) < EFFORTS.indexOf(chosen))
    return lower.at(-1) ?? levels[0] ?? (offered.includes('on') ? 'on' : undefined)
}

/** Says that the model uses another level than the chosen one, or nothing when it doesn't. */
export function replacedNote(chosen: Effort | null | undefined, offered: Effort[]): string | undefined {
    const used = fitEffort(chosen, offered)
    if (!chosen || used === chosen || offered.length === 0) return undefined
    return `${LABEL[chosen]} isn’t on this model, so it uses ${used ? LABEL[used] : 'its default'}.`
}
