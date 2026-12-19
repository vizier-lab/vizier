import { ActionBar, Button, ImportFileSection, LeftOutNote, Notice } from '@vizier/design'
import { useEffect, useMemo, useRef, useState } from 'react'
import { useBlocker, useLocation, useNavigate, useSearchParams } from 'react-router'
import type { ExportPart } from '../api/endpoints/agentFile'
import { importFromFile } from '../lib/createAgent'
import { bytes } from '../lib/format'
import { integrationKinds, type Kind } from '../api/endpoints/integrations'
import { choicesOf, draftOf, dropImport, heldImport, heldParts, importSectionOf, leftOutItems, requirementProblems, startingDecisions, type ImportDecisions } from '../lib/importDraft'
import { ImportSections } from '../screens/agents/ImportSections'
import { maySelfManage, usePermissions } from '../lib/access'
import { draftProblems, hasAnswers, newDraft, withoutTurnedOff, type AgentDraft } from '../lib/agentDraft'
import { AgentSettings, foldOf, sectionOf } from '../screens/agents/settings/AgentSettings'
import { useAddonKinds, useCreate, withNewAgent } from '../screens/agents/NewAgent'
import { ConfirmDialog } from '../screens/shared/ConfirmDialog'
import { PageFrame } from '../screens/shared/PageFrame'

/** Custom needs only a name and a model; the prompt and everything else may stay empty. */
export function customProblems(draft: AgentDraft, kinds: Parameters<typeof draftProblems>[2]): Record<string, string> {
    const all = draftProblems(draft, 'all', kinds)
    delete all.systemPrompt
    return all
}

/** Custom: every setting of an agent that doesn't exist yet, on one page. Nothing is saved until Create. */
export default function AgentNew() {
    const navigate = useNavigate()
    const location = useLocation()
    const [params] = useSearchParams()
    const permissions = usePermissions()
    const kinds = useAddonKinds()
    // A draft from Guided arrives in the router state, with every answer so far.
    const handed = (location.state as { draft?: AgentDraft } | null)?.draft
    // A file picked from the rail's +, held for this visit only.
    const [imported] = useState(() => (params.get('import') === '1' ? heldImport() : undefined))
    const [parts, setParts] = useState<ExportPart[]>(() => (imported ? heldParts(imported.plan) : []))
    const [draft, setDraft] = useState<AgentDraft>(() => (imported ? draftOf(imported.plan) : (handed ?? newDraft('custom'))))
    const [decisions, setDecisions] = useState<ImportDecisions | undefined>(() => (imported ? startingDecisions(imported.plan) : undefined))
    // The field a refused import named, until the person changes something.
    const [refusedField, setRefusedField] = useState<string>()
    // An import is one request that can take a while: the button waits with it.
    const [importing, setImporting] = useState(false)
    // Channels' and MCP servers' kinds too: the file's integrations can be of any family.
    const [allKinds, setAllKinds] = useState<Kind[]>()
    useEffect(() => {
        if (!imported) return
        Promise.all((['addon', 'channel', 'mcp'] as const).map((f) => integrationKinds(f).catch(() => [] as Kind[]))).then((lists) => setAllKinds(lists.flat()))
    }, [imported])
    const [tried, setTried] = useState(false)
    const [refused, setRefused] = useState<string>()
    const [reveal, setReveal] = useState<{ fold: string; at: number }>()
    const leaving = useRef(false)

    useEffect(() => {
        if (kinds) setDraft((d) => withoutTurnedOff(d, kinds))
    }, [kinds])

    useEffect(() => dropImport, [])

    const problems = useMemo(
        () => ({ ...customProblems(draft, kinds), ...(imported && decisions ? requirementProblems(imported.plan, draft, decisions) : {}) }),
        [draft, kinds, imported, decisions]
    )
    const shown = tried ? { ...problems, ...(refusedField && refused ? { [refusedField]: refused } : {}) } : {}

    // An import always asks: the file would have to be picked again.
    const unsaved = () => (!!imported || hasAnswers(draft, kinds)) && !leaving.current
    const blocker = useBlocker(unsaved)
    useEffect(() => {
        const warn = (e: BeforeUnloadEvent) => {
            if (unsaved()) e.preventDefault()
        }
        window.addEventListener('beforeunload', warn)
        return () => window.removeEventListener('beforeunload', warn)
    }, [draft, kinds]) // eslint-disable-line react-hooks/exhaustive-deps

    const create = useCreate((back, reason, field) => {
        setDraft(back)
        setRefused(reason)
        setImporting(false)
        if (field) {
            setRefusedField(field)
            setTried(true)
            reach(field)
        }
        leaving.current = false
    })

    // Scroll to the section a problem is in and focus its first field.
    const reach = (field: string) => {
        const section = (imported && importSectionOf(imported.plan, field)) || sectionOf(field)
        const fold = foldOf(field)
        if (fold) setReveal({ fold, at: Date.now() })
        requestAnimationFrame(() => {
            const el = document.getElementById(section)
            el?.scrollIntoView({ block: 'start', behavior: 'smooth' })
            el?.querySelector<HTMLElement>('[aria-invalid=true], input, button')?.focus({ preventScroll: true })
        })
    }

    const submit = () => {
        const first = Object.keys(problems)[0]
        if (first) {
            setTried(true)
            reach(first)
            return
        }
        setRefused(undefined)
        leaving.current = true
        setRefusedField(undefined)
        if (imported) {
            setImporting(true)
            create(draft, (d) => importFromFile(imported.file, choicesOf(imported.plan, d, parts, decisions)))
        }
        else create(draft)
    }

    const plan = imported?.plan
    const newer = plan?.notes.find((n) => n.kind === 'newer_vizier')

    return (
        <PageFrame
            title={imported ? `Import ${draft.form.name || plan?.agent.name}` : 'New agent'}
            width="narrow"
            actions={
                imported ? undefined : (
                    <Button onClick={() => navigate(`${withNewAgent('/')}&step=who`)}>
                        Use Guided instead
                    </Button>
                )
            }
        >
            {refused && (
                <Notice tone="failed" title={imported ? `${draft.form.name} wasn’t imported` : 'The agent wasn’t created'}>
                    {refused}
                </Notice>
            )}
            {imported && plan && <LeftOutNote agentName={draft.form.name || plan.agent.name} items={leftOutItems(plan)} />}
            {imported && plan && (
                <ImportFileSection
                    id="from-file"
                    agentName={draft.form.name || plan.agent.name}
                    facts={[
                        imported.file.name,
                        bytes(plan.file.bytes),
                        `Vizier ${plan.file.vizier_version}`,
                        ...(plan.file.written_at ? [new Date(plan.file.written_at).toLocaleDateString(undefined, { dateStyle: 'long' })] : []),
                    ].join(' · ')}
                    newer={newer ? { version: newer.version } : undefined}
                    parts={plan.parts}
                    chosen={parts}
                    onChosen={setParts}
                />
            )}
            <AgentSettings
                mode="create"
                draft={draft}
                onDraft={setDraft}
                errors={shown}
                maySelfManage={maySelfManage(permissions)}
                kinds={kinds}
                permissions={permissions}
                reveal={reveal}
                modelNote={
                    plan?.model.state === 'provider_not_connected' && draft.form.provider === plan.agent.provider
                        ? `From the file. ${plan.agent.provider} isn’t connected here.`
                        : undefined
                }
                importing={
                    plan && decisions ? (
                        <ImportSections
                            agentName={draft.form.name || plan.agent.name}
                            plan={plan}
                            decisions={decisions}
                            onDecisions={setDecisions}
                            kinds={allKinds}
                            errors={shown}
                        />
                    ) : undefined
                }
            />
            <ActionBar
                className="-mb-20 sm:-mb-24"
                end={
                    <>
                        <Button onClick={() => navigate(-1)} disabled={importing}>
                            Cancel
                        </Button>
                        <Button variant="primary" icon={importing ? undefined : 'plus'} onClick={submit} disabled={importing}>
                            {importing ? 'Importing…' : 'Create agent'}
                        </Button>
                    </>
                }
            />
            <ConfirmDialog
                open={blocker.state === 'blocked'}
                title={imported ? 'Discard this import?' : 'Discard this agent?'}
                message={imported ? 'Nothing from the file is kept. You’d pick it again to import it.' : 'What you entered is not saved anywhere.'}
                confirmLabel="Discard"
                onConfirm={() => blocker.proceed?.()}
                onCancel={() => blocker.reset?.()}
            />
        </PageFrame>
    )
}
