import { Button, EntryList, EntryRow, Icon, SettingsSection } from '@vizier/design'
import type { ImportPlan } from '../../../api/endpoints/agentFile'
import type { AgentDraft } from '../../../lib/agentDraft'
import { AUTOMATION_GROUPS, CONNECTION_GROUPS, EXPORT_PARTS } from '../../../lib/exportChoice'
import { count } from '../../../lib/format'
import { setUpOf, type ImportDecisions } from '../../../lib/importDraft'
import { useModelNames } from '../../../lib/modelNames'
import { GROUPS, PARTS } from '../export/groups'
import { importItems, keptOf } from './groups'

type Props = {
    plan: ImportPlan
    draft: AgentDraft
    decisions: ImportDecisions
    /** What to know about the model and what will be made along with the agent. */
    notes: string[]
    onChoose: () => void
    onSettings: () => void
}

const Fact = ({ children }: { children?: string }) => (
    <span className="inline-flex items-center gap-12">
        {children}
        <Icon name="chevron-right" size={14} />
    </span>
)

/** What Create will make; each line of what it brings leads back to where it was chosen. */
export function ReviewStep({ plan, draft, decisions, notes, onChoose, onSettings }: Props) {
    const names = useModelNames(draft.form.provider, draft.form.model)
    const parts = EXPORT_PARTS.filter((p) => decisions.parts.includes(p)).map((p) => PARTS[p].name)
    const connections = CONNECTION_GROUPS.flatMap((g) => importItems(plan, g).filter((i) => keptOf(decisions, g).includes(i.id)))
    const inFile = CONNECTION_GROUPS.some((g) => importItems(plan, g).length > 0)
    const secrets = setUpOf(plan, draft, decisions).secrets.filter((s) => decisions.secrets[s.name])
    const collections = (plan.collections ?? []).map((c) => c.requirement.name)
    return (
        <>
            <SettingsSection title="Agent">
                <EntryList aria-label="Agent">
                    <EntryRow
                        name={draft.form.name || plan.agent.name}
                        detail={draft.form.description.trim() || undefined}
                        action={
                            <Button size="sm" onClick={onSettings}>
                                Edit settings
                            </Button>
                        }
                    />
                    <EntryRow name="Model" detail={names.label || draft.form.model} />
                </EntryList>
                {notes.map((note) => (
                    <p key={note} className="type-small text-muted">
                        {note}
                    </p>
                ))}
            </SettingsSection>
            <SettingsSection title="Brings">
                <EntryList aria-label="Brings">
                    <EntryRow name="Memory and files" detail={parts.map((p, i) => (i === 0 ? p : p.toLowerCase())).join(', ') || 'None'} fact={<Fact />} onSelect={onChoose} />
                    {inFile && <EntryRow name="Connections" detail={connections.map((c) => c.name).join(', ') || 'None'} fact={<Fact>{count(connections.length)}</Fact>} onSelect={onChoose} />}
                    {AUTOMATION_GROUPS.filter((g) => importItems(plan, g).length > 0).map((g) => (
                        <EntryRow key={g} name={GROUPS[g].title} detail="Each on or off as it was" fact={<Fact>{count(keptOf(decisions, g).length)}</Fact>} onSelect={onChoose} />
                    ))}
                    {secrets.length > 0 && <EntryRow name="Secrets" detail={secrets.map((s) => s.name).join(', ')} fact={<Fact>{count(secrets.length)}</Fact>} onSelect={onChoose} />}
                    {collections.length > 0 && <EntryRow name="Collections" detail={collections.join(', ')} fact={<Fact>{count(collections.length)}</Fact>} onSelect={onChoose} />}
                </EntryList>
            </SettingsSection>
        </>
    )
}
