import type { ExportItem, ExportPart, ExportSelection, ExportSummary, GoneItem } from '../api/endpoints/agentFile'
import { cadence } from './cron'

/** The groups an export offers item by item, as the page's `all` names them. */
export type ExportGroup = 'channel' | 'addon' | 'mcp' | 'schedules' | 'triggers'
export const CONNECTION_GROUPS = ['channel', 'addon', 'mcp'] as const
export const AUTOMATION_GROUPS = ['schedules', 'triggers'] as const
export const isExportGroup = (v: string | null): v is ExportGroup => [...CONNECTION_GROUPS, ...AUTOMATION_GROUPS].includes(v as never)

export const EXPORT_PARTS: ExportPart[] = ['memories', 'journal', 'artifacts', 'history']

/** Everything the agent is, and nothing that would start working by itself on the other install. */
export function startingChoice(summary: ExportSummary): ExportSelection {
    return {
        parts: ['memories', 'journal', 'artifacts'],
        settings: true,
        integrations: summary.integration_items.map((i) => i.id),
        schedules: [],
        triggers: [],
    }
}

/** Which list of the choice a group's items are in. */
const listOf = (group: ExportGroup): 'integrations' | 'schedules' | 'triggers' => (group === 'schedules' || group === 'triggers' ? group : 'integrations')

export function itemsOf(summary: ExportSummary, group: ExportGroup): ExportItem[] {
    if (group === 'schedules') return summary.schedule_items
    if (group === 'triggers') return summary.trigger_items
    return summary.integration_items.filter((i) => i.family === group)
}

export const pickedOf = (choice: ExportSelection, group: ExportGroup): string[] => choice[listOf(group)]

/** Includes these ids, or leaves them out. Nothing else in the choice changes. */
export function pick(choice: ExportSelection, group: ExportGroup, ids: string[], on: boolean): ExportSelection {
    const list = listOf(group)
    const rest = choice[list].filter((id) => !ids.includes(id))
    return { ...choice, [list]: on ? [...rest, ...ids] : rest }
}

export const pickPart = (choice: ExportSelection, part: ExportPart, on: boolean): ExportSelection => {
    const rest = choice.parts.filter((p) => p !== part)
    return { ...choice, parts: on ? [...rest, part] : rest }
}

/** Settings go along only with a connection to belong to. */
export const withSettings = (choice: ExportSelection) => choice.settings && choice.integrations.length > 0

/** The choice without what the agent no longer has. What it has gained stays out until it is picked. */
export function keepExisting(choice: ExportSelection, summary: ExportSummary): ExportSelection {
    const has = (items: ExportItem[]) => (id: string) => items.some((i) => i.id === id)
    return {
        ...choice,
        integrations: choice.integrations.filter(has(summary.integration_items)),
        schedules: choice.schedules.filter(has(summary.schedule_items)),
        triggers: choice.triggers.filter(has(summary.trigger_items)),
    }
}

/** The names of the items a refused export says are gone, as the page showed them. */
export function goneNames(gone: GoneItem[], summary: ExportSummary): string[] {
    const items = { integration: summary.integration_items, schedule: summary.schedule_items, trigger: summary.trigger_items }
    return gone.map((g) => items[g.what]?.find((i) => i.id === g.id)?.name ?? g.id)
}

/** What is posted: settings are asked for only where they can mean something. */
export const selectionOf = (choice: ExportSelection): ExportSelection => ({ ...choice, settings: withSettings(choice) })

/** A `.vz` holds something besides the definition; without any of it, a Vizierfile does. */
export const isArchive = (choice: ExportSelection) => choice.parts.length > 0 || withSettings(choice)

/** The file as it will be saved, named as the server names it, and about how big. */
export function exportFile(agentId: string, agentName: string, choice: ExportSelection, summary: ExportSummary): { name: string; bytes: number } {
    const bytes = choice.parts.reduce((sum, part) => sum + (summary.parts[part]?.bytes ?? 0), summary.definition_bytes)
    if (isArchive(choice)) return { name: `${agentId}.vz`, bytes }
    const name = agentName.replace(/[^\p{L}\p{N}_-]/gu, '-').replace(/^-+|-+$/g, '')
    return { name: `${name || agentId}.Vizierfile`, bytes }
}

/** How often a schedule runs, or when it runs once. */
export const timingOf = (schedule: ExportItem['schedule']): string | undefined => {
    if (!schedule) return undefined
    return 'cron' in schedule ? cadence(schedule.cron) : `Once, ${new Date(schedule.at).toLocaleDateString(undefined, { dateStyle: 'medium' })}`
}

/** Names more than one item has: those rows show their id too. */
export function sharedNames(items: { name: string }[]): Set<string> {
    const seen = new Set<string>()
    const shared = new Set<string>()
    for (const { name } of items) (seen.has(name) ? shared : seen).add(name)
    return shared
}
