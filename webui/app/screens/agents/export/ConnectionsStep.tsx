import { EntryList, EntryRow, PickSection, SettingsSection, Switch } from '@vizier/design'
import type { ExportSelection, ExportSummary } from '../../../api/endpoints/agentFile'
import { CONNECTION_GROUPS, itemsOf, pick, withSettings, type ExportGroup } from '../../../lib/exportChoice'
import { GROUPS, pickItems } from './groups'

type Props = {
    summary: ExportSummary
    choice: ExportSelection
    onChoice: (next: ExportSelection) => void
    onOpenAll: (group: ExportGroup) => void
}

/** Connections: each one by itself, and whether their ordinary settings go along. */
export function ConnectionsStep({ summary, choice, onChoice, onOpenAll }: Props) {
    if (summary.integration_items.length === 0) return <p className="pt-24 type-ui-para text-muted">It has no channels, addons or MCP servers to include.</p>
    const none = choice.integrations.length === 0
    const settings = withSettings(choice)
    const servers = settings && itemsOf(summary, 'mcp').some((i) => choice.integrations.includes(i.id))
    return (
        <>
            {CONNECTION_GROUPS.map((group) => (
                <PickSection
                    key={group}
                    title={GROUPS[group].title}
                    noun={GROUPS[group].noun}
                    items={pickItems(group, itemsOf(summary, group))}
                    picked={choice.integrations}
                    onPick={(id, on) => onChoice(pick(choice, group, [id], on))}
                    onOpenAll={() => onOpenAll(group)}
                />
            ))}
            <SettingsSection title="Settings" description="Keys never leave this install.">
                <EntryList aria-label="Settings">
                    <EntryRow
                        name="Include their settings"
                        detail={none ? 'No connection is included' : 'Servers, channels and options'}
                        off={!settings || undefined}
                        action={<Switch aria-label="Include their settings" checked={settings} disabled={none} onCheckedChange={(on) => onChoice({ ...choice, settings: on })} />}
                    />
                </EntryList>
                {servers && (
                    <p className="type-small text-muted">
                        A key typed into an MCP server’s arguments or address counts as a setting and goes along. Check those first.
                    </p>
                )}
            </SettingsSection>
        </>
    )
}
