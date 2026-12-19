import { ActionBar, Button, ImportFileSection, Notice } from '@vizier/design'
import { useEffect, useMemo, useRef, useState } from 'react'
import { useBlocker, useLocation, useNavigate, useSearchParams } from 'react-router'
import type { ExportPart } from '../api/endpoints/agentFile'
import { importFromFile } from '../lib/createAgent'
import { bytes } from '../lib/format'
import { choicesOf, draftOf, dropImport, heldImport, heldParts } from '../lib/importDraft'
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
    const [tried, setTried] = useState(false)
    const [refused, setRefused] = useState<string>()
    const [reveal, setReveal] = useState<{ fold: string; at: number }>()
    const leaving = useRef(false)

    useEffect(() => {
        if (kinds) setDraft((d) => withoutTurnedOff(d, kinds))
    }, [kinds])

    useEffect(() => dropImport, [])

    const problems = useMemo(() => customProblems(draft, kinds), [draft, kinds])
    const shown = tried ? problems : {}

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

    const create = useCreate((back, reason) => {
        setDraft(back)
        setRefused(reason)
        leaving.current = false
    })

    const submit = () => {
        const first = Object.keys(problems)[0]
        if (first) {
            setTried(true)
            const section = sectionOf(first)
            const fold = foldOf(first)
            if (fold) setReveal({ fold, at: Date.now() })
            requestAnimationFrame(() => {
                const el = document.getElementById(section)
                el?.scrollIntoView({ block: 'start', behavior: 'smooth' })
                el?.querySelector<HTMLElement>('[aria-invalid=true], input, button')?.focus({ preventScroll: true })
            })
            return
        }
        setRefused(undefined)
        leaving.current = true
        if (imported) create(draft, (d) => importFromFile(imported.file, choicesOf(imported.plan, d, parts)))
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
            />
            <ActionBar
                className="-mb-20 sm:-mb-24"
                end={
                    <>
                        <Button onClick={() => navigate(-1)}>
                            Cancel
                        </Button>
                        <Button variant="primary" icon="plus" onClick={submit}>
                            Create agent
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
