import { EntryList, EntryRow, PickSection, SettingsSection, Switch } from '@vizier/design'
import type { ExportPart, ExportSelection, ExportSummary } from '../../../api/endpoints/agentFile'
import { itemsOf, pickPart, withSettings } from '../../../lib/exportChoice'
import { othersNote, partItems, SERVER_KEYS_NOTE } from './groups'

type Props = { summary: ExportSummary; choice: ExportSelection; onChoice: (next: ExportSelection) => void }

/** What the agent gathered, and its conversations. */
export function MemoryList({ agentName, summary, choice, onChoice }: Props & { agentName: string }) {
    return (
        <PickSection
            title="What it gathered"
            description="Settings, prompt, skills and functions always go."
            noun={['part', 'parts']}
            items={partItems(summary)}
            picked={choice.parts}
            onPick={(part, on) => onChoice(pickPart(choice, part as ExportPart, on))}
        >
            {choice.parts.includes('history') && summary.other_authors > 0 && (
                <p role="status" className="type-small text-muted">
                    {othersNote(agentName, summary.other_authors)}
                </p>
            )}
        </PickSection>
    )
}

/** Whether the connections' ordinary settings go along; shown under each list of connections. */
export function ConnectionSettings({ summary, choice, onChoice }: Props) {
    const none = choice.integrations.length === 0
    const settings = withSettings(choice)
    const servers = settings && itemsOf(summary, 'mcp').some((i) => choice.integrations.includes(i.id))
    return (
        <SettingsSection title="Settings" description="For every connection. Keys never leave this install.">
            <EntryList aria-label="Settings">
                <EntryRow
                    name="Include their settings"
                    detail={none ? 'No connection is included' : 'Servers, channels and options'}
                    off={!settings || undefined}
                    action={<Switch aria-label="Include their settings" checked={settings} disabled={none} onCheckedChange={(on) => onChoice({ ...choice, settings: on })} />}
                />
            </EntryList>
            {servers && <p className="type-small text-muted">{SERVER_KEYS_NOTE}</p>}
        </SettingsSection>
    )
}
