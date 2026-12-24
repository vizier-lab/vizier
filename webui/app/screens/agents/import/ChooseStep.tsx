import { Icon, LeftOutNote, Notice, PickSection } from '@vizier/design'
import type { ExportPart, ImportPlan } from '../../../api/endpoints/agentFile'
import type { Kind } from '../../../api/endpoints/integrations'
import { AUTOMATION_GROUPS, CONNECTION_GROUPS, EXPORT_PARTS, type ExportGroup } from '../../../lib/exportChoice'
import { heldParts, leftOutItems, type ImportDecisions } from '../../../lib/importDraft'
import { GROUPS } from '../export/groups'
import { PARTS } from '../export/MemoryStep'
import { importItems, keep, keptOf } from './groups'

const SAYS: Partial<Record<ExportGroup, string>> = {
    schedules: 'Each stays on or off as it was.',
    triggers: 'Each stays on or off as it was. Webhooks get a new address.',
}

type Props = {
    agentName: string
    plan: ImportPlan
    kinds?: Kind[]
    decisions: ImportDecisions
    onDecisions: (next: ImportDecisions) => void
    onOpenAll: (group: ExportGroup) => void
}

/** Choose: everything in the file, which all comes along unless it is left out here. */
export function ChooseStep({ agentName, plan, kinds, decisions, onDecisions, onOpenAll }: Props) {
    const held = heldParts(plan)
    const newer = plan.notes.find((n) => n.kind === 'newer_vizier')
    const left = leftOutItems(plan)
    const written = plan.file.written_at && new Date(plan.file.written_at).toLocaleDateString(undefined, { dateStyle: 'long' })
    const facts = [`Vizier ${plan.file.vizier_version}`, written].filter(Boolean).join(', ')
    const groups = [...CONNECTION_GROUPS, ...AUTOMATION_GROUPS]
    const nothing = held.length === 0 && groups.every((g) => importItems(plan, g).length === 0)
    return (
        <>
            {(newer || left.length > 0) && (
                <div className="flex flex-col gap-12 pt-20">
                    {newer && <Notice title={`Made by a newer Vizier (${newer.version})`}>Settings this version doesn’t know are left out.</Notice>}
                    <LeftOutNote agentName={agentName} items={left} />
                </div>
            )}
            {nothing && <p className="pt-24 type-ui-para text-muted">The file holds only {agentName}’s settings, prompt, skills and functions. There is nothing to choose.</p>}
            <PickSection
                title="From the file"
                description={facts}
                noun={['part', 'parts']}
                items={EXPORT_PARTS.filter((p) => held.includes(p)).map((part) => ({ id: part, name: PARTS[part].name, lead: <Icon name={PARTS[part].icon} />, detail: PARTS[part].says(plan.parts[part]!) }))}
                picked={decisions.parts}
                onPick={(part, on) => {
                    const rest = decisions.parts.filter((p) => p !== part)
                    onDecisions({ ...decisions, parts: on ? [...rest, part as ExportPart] : rest })
                }}
            />
            {groups.map((group) => (
                <PickSection
                    key={group}
                    title={GROUPS[group].title}
                    description={SAYS[group]}
                    noun={GROUPS[group].noun}
                    items={importItems(plan, group, kinds)}
                    picked={keptOf(decisions, group)}
                    onPick={(id, on) => onDecisions(keep(decisions, group, [id], on))}
                    onOpenAll={() => onOpenAll(group)}
                />
            ))}
        </>
    )
}
