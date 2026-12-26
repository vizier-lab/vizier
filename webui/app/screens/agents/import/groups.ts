import type { ImportPlan } from '../../../api/endpoints/agentFile'
import type { Kind } from '../../../api/endpoints/integrations'
import type { ExportGroup } from '../../../lib/exportChoice'
import type { ImportDecisions } from '../../../lib/importDraft'
import { APP_FEATURE_KINDS } from '../../../lib/integrations'
import { pickItems } from '../export/groups'

const listOf = (group: ExportGroup): 'integrations' | 'schedules' | 'triggers' => (group === 'schedules' || group === 'triggers' ? group : 'integrations')

/** What the file holds of a group, as rows to pick from. */
export function importItems(plan: ImportPlan, group: ExportGroup, kinds?: Kind[]) {
    const items =
        group === 'schedules'
            ? plan.schedules.map((s) => ({ id: s.slug, name: s.title, schedule: s.schedule }))
            : group === 'triggers'
              ? plan.triggers.map((t) => ({ id: t.slug, name: t.title, kind: t.kind }))
              : plan.integrations.filter((r) => r.family === group && !APP_FEATURE_KINDS.has(r.kind)).map((r) => ({ id: r.name, name: r.name, kind: r.kind }))
    return pickItems(group, items, (kind) => kinds?.find((k) => k.id === kind)?.name)
}

export const keptOf = (decisions: ImportDecisions, group: ExportGroup): string[] => decisions[listOf(group)]

/** Brings these along, or leaves them behind. */
export function keep(decisions: ImportDecisions, group: ExportGroup, ids: string[], on: boolean): ImportDecisions {
    const list = listOf(group)
    const rest = decisions[list].filter((id) => !ids.includes(id))
    return { ...decisions, [list]: on ? [...rest, ...ids] : rest }
}
