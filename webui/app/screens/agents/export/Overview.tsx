import { EntryList, EntryRow, Icon, SettingsSection } from '@vizier/design'
import type { ExportSelection, ExportSummary } from '../../../api/endpoints/agentFile'
import { AUTOMATION_GROUPS, CONNECTION_GROUPS, EXPORT_PARTS, itemsOf, pickedOf, withSettings, type ExportGroup } from '../../../lib/exportChoice'
import { GROUPS, othersNote, PARTS, SERVER_KEYS_NOTE } from './groups'

/** A list the overview opens to change what goes. */
export type ExportList = ExportGroup | 'memory'

const Fact = ({ children }: { children?: string }) => (
    <span className="inline-flex items-center gap-12">
        {children}
        <Icon name="chevron-right" size={14} />
    </span>
)

/** Everything the file will hold; each line opens the list it is chosen from. */
export function Overview({ agentName, summary, choice, onOpen }: { agentName: string; summary: ExportSummary; choice: ExportSelection; onOpen: (list: ExportList) => void }) {
    const parts = EXPORT_PARTS.filter((p) => choice.parts.includes(p)).map((p) => PARTS[p].name)
    const row = (group: ExportGroup) => {
        const items = itemsOf(summary, group)
        if (items.length === 0) return null
        const on = items.filter((i) => pickedOf(choice, group).includes(i.id))
        return (
            <EntryRow
                key={group}
                name={GROUPS[group].title}
                detail={on.slice(0, 5).map((i) => i.name).join(', ')}
                fact={<Fact>{on.length === 0 ? 'None' : on.length === items.length ? `All ${items.length}` : `${on.length} of ${items.length}`}</Fact>}
                onSelect={() => onOpen(group)}
            />
        )
    }
    const collections = summary.collections ?? []
    const settings = withSettings(choice)
    const servers = settings && itemsOf(summary, 'mcp').some((i) => choice.integrations.includes(i.id))
    return (
        <>
            <SettingsSection title="Always">
                <EntryList aria-label="Always">
                    <EntryRow name="Agent" detail="Settings, prompt, skills and functions" />
                    {summary.secrets > 0 && <EntryRow name="Secrets" detail="Their names, never their values" fact={String(summary.secrets)} />}
                    {collections.length > 0 && <EntryRow name="Collections" detail={collections.join(', ')} fact={String(collections.length)} />}
                </EntryList>
            </SettingsSection>
            <SettingsSection title="Memory and files">
                <EntryList aria-label="Memory and files">
                    <EntryRow
                        name={parts.length === 0 ? 'None' : `${parts.length} of ${EXPORT_PARTS.length}`}
                        detail={parts.map((p, i) => (i === 0 ? p : p.toLowerCase())).join(', ')}
                        fact={<Fact />}
                        onSelect={() => onOpen('memory')}
                    />
                </EntryList>
                {choice.parts.includes('history') && summary.other_authors > 0 && (
                    <p role="status" className="type-small text-muted">
                        {othersNote(agentName, summary.other_authors)}
                    </p>
                )}
            </SettingsSection>
            {summary.integration_items.length > 0 && (
                <SettingsSection
                    title="Connections"
                    description={choice.integrations.length === 0 ? undefined : settings ? 'With their settings, without keys.' : 'Names only, without settings or keys.'}
                >
                    <EntryList aria-label="Connections">{CONNECTION_GROUPS.map(row)}</EntryList>
                    {servers && <p className="type-small text-muted">{SERVER_KEYS_NOTE}</p>}
                </SettingsSection>
            )}
            {AUTOMATION_GROUPS.some((g) => itemsOf(summary, g).length > 0) && (
                <SettingsSection title="Automation">
                    <EntryList aria-label="Automation">{AUTOMATION_GROUPS.map(row)}</EntryList>
                </SettingsSection>
            )}
        </>
    )
}
