import { Icon, PickSection, type IconName } from '@vizier/design'
import type { ExportPart, ExportSelection, ExportSummary, PartSize } from '../../../api/endpoints/agentFile'
import { EXPORT_PARTS, pickPart } from '../../../lib/exportChoice'
import { bytes, count } from '../../../lib/format'

const many = (n: number, one: string, more = `${one}s`) => `${count(n)} ${n === 1 ? one : more}`

export const PARTS: Record<ExportPart, { name: string; icon: IconName; says: (size: PartSize) => string }> = {
    memories: { name: 'Memories', icon: 'memory', says: (s) => many(s.count, 'document') },
    journal: { name: 'Learning journal', icon: 'notebook-pen', says: (s) => many(s.count, 'entry', 'entries') },
    artifacts: { name: 'Artifacts', icon: 'folder', says: (s) => (s.count ? `${many(s.count, 'file')}, ${bytes(s.bytes)}` : 'No files') },
    history: { name: 'Chat history', icon: 'chat', says: (s) => many(s.count, 'conversation') + (s.bytes ? `, ${bytes(s.bytes)} with files` : '') },
}

/** Memory and files: what the agent gathered, and its conversations. */
export function MemoryStep({ agentName, summary, choice, onChoice }: { agentName: string; summary: ExportSummary; choice: ExportSelection; onChoice: (next: ExportSelection) => void }) {
    const others = summary.other_authors
    return (
        <PickSection
            title="What it gathered"
            description="Settings, prompt, skills and functions always go."
            noun={['part', 'parts']}
            items={EXPORT_PARTS.map((part) => {
                const blocked = part === 'history' && !summary.history_allowed
                return {
                    id: part,
                    name: PARTS[part].name,
                    lead: <Icon name={PARTS[part].icon} />,
                    detail: blocked ? 'Your role can’t share conversations' : PARTS[part].says(summary.parts[part] ?? { count: 0, bytes: 0 }),
                    blocked,
                }
            })}
            picked={choice.parts}
            onPick={(part, on) => onChoice(pickPart(choice, part as ExportPart, on))}
        >
            {choice.parts.includes('history') && others > 0 && (
                <p role="status" className="type-small text-muted">
                    Includes what {many(others, 'other person', 'other people')} wrote to {agentName}. Anyone with the file can read it.
                </p>
            )}
        </PickSection>
    )
}
