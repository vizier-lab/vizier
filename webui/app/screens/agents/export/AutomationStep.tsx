import { PickSection } from '@vizier/design'
import type { ExportSelection, ExportSummary } from '../../../api/endpoints/agentFile'
import { AUTOMATION_GROUPS, itemsOf, pick, pickedOf, type ExportGroup } from '../../../lib/exportChoice'
import { GROUPS, pickItems } from './groups'

export const AUTOMATION_SAYS = { schedules: 'Each stays on or off as it is.', triggers: 'Each stays on or off as it is. Webhooks get a new address on import.' }

type Props = {
    summary: ExportSummary
    choice: ExportSelection
    onChoice: (next: ExportSelection) => void
    onOpenAll: (group: ExportGroup) => void
}

/** Automation: schedules and triggers, which start out left behind. */
export function AutomationStep({ summary, choice, onChoice, onOpenAll }: Props) {
    if (AUTOMATION_GROUPS.every((group) => itemsOf(summary, group).length === 0))
        return <p className="pt-24 type-ui-para text-muted">It has no schedules or triggers to include.</p>
    return AUTOMATION_GROUPS.map((group) => (
        <PickSection
            key={group}
            title={GROUPS[group].title}
            description={AUTOMATION_SAYS[group]}
            noun={GROUPS[group].noun}
            items={pickItems(group, itemsOf(summary, group))}
            picked={pickedOf(choice, group)}
            onPick={(id, on) => onChoice(pick(choice, group, [id], on))}
            onOpenAll={() => onOpenAll(group)}
        />
    ))
}
