import { EmptyState, Notice, StepBar } from '@vizier/design'
import { useEffect, useMemo, useRef, useState } from 'react'
import { useBlocker, useNavigate, useSearchParams } from 'react-router'
import type { ImportPlan } from '../api/endpoints/agentFile'
import { integrationKinds, type Kind } from '../api/endpoints/integrations'
import { maySelfManage, usePermissions } from '../lib/access'
import { draftFacts } from '../lib/agentFacts'
import type { AgentDraft } from '../lib/agentDraft'
import { useCatalogueProviders } from '../lib/catalogue'
import { importFromFile } from '../lib/createAgent'
import { isExportGroup, type ExportGroup } from '../lib/exportChoice'
import { bytes, count } from '../lib/format'
import { choicesOf, draftOf, modelNotes, nothingToSetUp, requirementOf, setUpOf, startingDecisions, stepOf, useImport, type HeldImport, type ImportDecisions } from '../lib/importDraft'
import { isConnected } from '../lib/mediaProviders'
import { GroupList, PickAll } from '../screens/agents/export/GroupList'
import { GROUPS } from '../screens/agents/export/groups'
import { BesideCard } from '../screens/agents/import/ImportCard'
import { ChooseStep } from '../screens/agents/import/ChooseStep'
import { importItems, keep, keptOf } from '../screens/agents/import/groups'
import { SetupStep } from '../screens/agents/import/SetupStep'
import { UploadStep } from '../screens/agents/import/UploadStep'
import { useCreate } from '../screens/agents/NewAgent'
import { IMPORT_PATH, openImport } from '../screens/agents/openImport'
import { AgentSettings, foldOf, sectionOf } from '../screens/agents/settings/AgentSettings'
import { Steps } from '../screens/agents/Steps'
import { ConfirmDialog } from '../screens/shared/ConfirmDialog'
import { useListView } from '../screens/shared/Entries'
import { PageFrame } from '../screens/shared/PageFrame'
import { useSession } from '../stores/session'
import { customProblems } from './agent-new'

const BAR = 'mt-auto -mb-20 sm:-mb-24'
const LABELS = { upload: 'Upload', choose: 'Choose', setup: 'Set up', review: 'Review' }
type Step = keyof typeof LABELS
const STEPS = Object.keys(LABELS) as Step[]

/** The page's names for the fields a refused create names in the request. */
const FIELD: Record<string, string> = { 'agent.agent_id': 'agentId', 'agent.name': 'name', 'agent.provider': 'provider', 'agent.model': 'model' }

/**
 * Out of the page, to where the person came from: past the steps and the file picked again, each of
 * which is an entry in the history. Home when the page was opened by its address.
 */
function useLeave() {
    const navigate = useNavigate()
    const index = () => (window.history.state as { idx?: number } | null)?.idx ?? 0
    const entry = useRef(index())
    return () => (entry.current > 0 ? navigate(entry.current - 1 - index()) : navigate('/'))
}

/** Import: a file sent and checked, then chosen from, completed and reviewed. Nothing is saved until Create. */
export default function AgentImport() {
    const held = useImport((s) => s.held)
    const seq = useImport((s) => s.seq)
    const drop = useImport((s) => s.drop)
    const may = useSession((s) => s.can('agents:create'))
    const navigate = useNavigate()
    const leave = useLeave()

    // Let go of once the person is really elsewhere: an effect may also be cleaned up and run again.
    useEffect(
        () => () => {
            setTimeout(() => {
                if (window.location.pathname !== IMPORT_PATH) drop()
            })
        },
        [drop]
    )

    if (!may)
        return (
            <PageFrame title="Import agent" width="column">
                <EmptyState title="You can’t import an agent" message="Your role can’t create agents." className="my-auto border-transparent!" />
            </PageFrame>
        )
    const onFile = (file: File) => openImport(file, navigate)
    if (held.stage === 'ready') return <ImportPage key={seq} held={held} onFile={onFile} onLeave={leave} />
    return (
        <PageFrame title="Import agent" width="column">
            <Steps label="Steps of the import" steps={STEPS.map((value) => ({ value, label: LABELS[value], disabled: value !== 'upload' }))} step="upload" onStep={() => {}} />
            <BesideCard stage={held.stage}>
                <UploadStep held={held} onFile={onFile} />
            </BesideCard>
            <StepBar className={BAR} backLabel="Cancel" onBack={leave} />
        </PageFrame>
    )
}

/** Everything after the file was read. */
function ImportPage({ held, onFile, onLeave }: { held: Extract<HeldImport, { stage: 'ready' }>; onFile: (file: File) => void; onLeave: () => void }) {
    const { plan, file } = held
    const navigate = useNavigate()
    const [params, setParams] = useSearchParams()
    const permissions = usePermissions()
    const view = useListView()
    const { providers } = useCatalogueProviders()
    const [draft, setDraft] = useState<AgentDraft>(() => draftOf(plan))
    const [decisions, setDecisions] = useState<ImportDecisions>(() => startingDecisions(plan))
    const [kinds, setKinds] = useState<Kind[]>()
    // Which problems are shown: all of a step's once Continue was pressed there.
    const [tried, setTried] = useState<{ setup?: boolean; review?: boolean }>({})
    const [refused, setRefused] = useState<{ reason: string; field?: string }>()
    const [creating, setCreating] = useState<{ /** Absent once it has all gone, and where that can't be known. */ sent?: number }>()
    const [reveal, setReveal] = useState<{ fold: string; at: number }>()
    // The agent's face is shown arriving once, not at each return to the step.
    const [arrived, setArrived] = useState(false)
    const leaving = useRef(false)

    useEffect(() => {
        void Promise.all((['addon', 'channel', 'mcp'] as const).map((f) => integrationKinds(f).catch(() => [] as Kind[]))).then((lists) => setKinds(lists.flat()))
    }, [])

    const connected = !!providers?.some((p) => p.id === draft.form.provider && isConnected(p))
    const setUp = useMemo(() => setUpOf(plan, draft, decisions, connected), [plan, draft, decisions, connected])
    const notes = modelNotes(plan, draft.form, providers?.filter(isConnected).map((p) => p.id))
    const settings = useMemo(() => customProblems(draft, undefined), [draft])
    const skip = nothingToSetUp(setUp)
    const left = Object.keys(setUp.problems).length
    // Until a row is opened or closed by hand, the first thing to set up is open.
    const [rows, setRows] = useState<string[]>()
    const open = rows ?? [...setUp.connections, ...setUp.secrets].slice(0, 1).map((r) => r.name)
    const toggle = (row: string, on: boolean) => setRows([...open.filter((n) => n !== row), ...(on ? [row] : [])])
    const name = draft.form.name || plan.agent.name

    const shut = (s: Step) => (s === 'setup' ? skip : s === 'review' ? left > 0 : false)
    const asked = params.get('step') as Step | null
    const step: Step = asked && STEPS.includes(asked) ? (shut(asked) ? (asked === 'review' ? 'setup' : 'review') : asked) : 'choose'
    const go = (next: Step) => {
        setArrived(true)
        setParams({ step: next })
    }

    // What was refused is shown on its row until something is changed.
    const refusal = refused?.field ? { [FIELD[refused.field] ?? refused.field]: refused.reason } : {}
    const edit = <T,>(set: (next: T) => void) => (next: T) => {
        set(next)
        setRefused(undefined)
    }

    // Only another page asks first: the steps and the lists are the same visit.
    const blocker = useBlocker(({ currentLocation, nextLocation }) => currentLocation.pathname !== nextLocation.pathname && !leaving.current)
    useEffect(() => {
        const warn = (e: BeforeUnloadEvent) => e.preventDefault()
        window.addEventListener('beforeunload', warn)
        return () => window.removeEventListener('beforeunload', warn)
    }, [])

    const reach = (field: string) => {
        const fold = foldOf(field)
        if (fold) setReveal({ fold, at: Date.now() })
        requestAnimationFrame(() => {
            const el = document.getElementById(sectionOf(field))
            el?.scrollIntoView({ block: 'start', behavior: 'smooth' })
            el?.querySelector<HTMLElement>('[aria-invalid=true], input, button')?.focus({ preventScroll: true })
        })
    }

    const create = useCreate((back, reason, field) => {
        leaving.current = false
        setCreating(undefined)
        setDraft(back)
        setRefused({ reason, field })
        const to = field ? stepOf(plan, field) : 'review'
        const row = field && requirementOf(plan, field)
        if (row) toggle(row, true)
        if (to !== 'review') go(to)
        else if (field) reach(FIELD[field] ?? field)
    })

    const submit = () => {
        const [first] = Object.keys(settings)
        if (first) {
            setTried((t) => ({ ...t, review: true }))
            reach(first)
            return
        }
        setRefused(undefined)
        setCreating({})
        leaving.current = true
        create(draft, (d) =>
            importFromFile(file, choicesOf(plan, d, decisions), ({ sent, total }) => setCreating(total > 0 && sent < total ? { sent: sent / total } : {}))
        )
    }

    const next = () => {
        if (step === 'upload') return go('choose')
        if (step === 'choose') return go(skip ? 'review' : 'setup')
        if (step === 'review') return submit()
        if (left === 0) return go('review')
        setTried((t) => ({ ...t, setup: true }))
        const [field] = Object.keys(setUp.problems)
        const row = requirementOf(plan, field)
        if (row) toggle(row, true)
    }
    const back = () => {
        if (step === 'review') return go(skip ? 'choose' : 'setup')
        if (step === 'setup') return go('choose')
        onLeave()
    }

    const replacement = useImport((s) => s.pending)
    const discard = (
        <ConfirmDialog
            open={blocker.state === 'blocked' || !!replacement}
            title="Discard this import?"
            message="Nothing from the file is kept. You’d pick it again to import it."
            confirmLabel="Discard"
            onConfirm={() => (replacement ? void useImport.getState().open(replacement) : blocker.proceed?.())}
            onCancel={() => (replacement ? useImport.setState({ pending: undefined }) : blocker.reset?.())}
        />
    )

    const group = params.get('all')
    if (step === 'choose' && isExportGroup(group) && importItems(plan, group).length > 0) {
        const list = {
            items: importItems(plan, group, kinds),
            picked: keptOf(decisions, group),
            onPick: (ids: string[], on: boolean) => edit(setDecisions)(keep(decisions, group, ids, on)),
            view,
        }
        return (
            <PageFrame title={GROUPS[group].title} width="column" back={{ href: `${IMPORT_PATH}?step=choose`, label: `Import ${name}` }} actions={<PickAll {...list} />}>
                <GroupList {...list} noun={GROUPS[group].noun[1]} />
                {discard}
            </PageFrame>
        )
    }

    return (
        <PageFrame title={`Import ${name}`} width="column">
            <Steps label="Steps of the import" steps={STEPS.map((value) => ({ value, label: LABELS[value], disabled: shut(value) || !!creating }))} step={step} onStep={go} />
            {refused && (
                <Notice tone="failed" title={`${name} wasn’t imported`} className="mt-20">
                    {refused.reason.replace(/[.\s]*$/, '')}. Nothing was changed.
                </Notice>
            )}
            {/* What the page says is what is being sent, so it can't be changed meanwhile. */}
            <div className="flex min-w-0 flex-col" inert={!!creating}>
                {step === 'upload' && (
                    <BesideCard stage="ready" form={draft.form} facts={draftFacts(draft)}>
                        <UploadStep held={held} onFile={onFile} />
                    </BesideCard>
                )}
                {step === 'choose' && (
                    <BesideCard stage="ready" form={draft.form} facts={draftFacts(draft)} arriving={!arrived} onArrived={() => setArrived(true)}>
                        <ChooseStep agentName={name} plan={plan} kinds={kinds} decisions={decisions} onDecisions={edit(setDecisions)} onOpenAll={(all: ExportGroup) => setParams({ step: 'choose', all })} />
                    </BesideCard>
                )}
                {step === 'setup' && (
                    <SetupStep
                        plan={plan}
                        setUp={setUp}
                        kinds={kinds}
                        draft={draft}
                        onDraft={edit(setDraft)}
                        decisions={decisions}
                        onDecisions={edit(setDecisions)}
                        open={open}
                        onOpen={toggle}
                        problems={{ ...(tried.setup ? setUp.problems : {}), ...refusal }}
                    />
                )}
                {step === 'review' && (
                    <AgentSettings
                        mode="create"
                        importing
                        modelNote={notes.map((note) => <span key={note} className="block">{note}</span>)}
                        draft={draft}
                        onDraft={edit(setDraft)}
                        errors={{ ...(tried.review ? settings : {}), ...refusal }}
                        maySelfManage={maySelfManage(permissions)}
                        permissions={permissions}
                        reveal={reveal}
                    />
                )}
            </div>
            <StepBar
                className={BAR}
                message={
                    step === 'setup' ? (
                        left === 0 ? (
                            'Everything is set up'
                        ) : (
                            `${left} left to set up`
                        )
                    ) : step === 'review' ? (
                        brings(plan, decisions)
                    ) : (
                        <>
                            <span className="type-code text-fg">{file.name}</span>, {bytes(file.size)}
                        </>
                    )
                }
                progress={
                    creating && {
                        label: creating.sent === undefined ? `Creating ${name}…` : `Sending ${file.name}…`,
                        value: creating.sent === undefined ? null : Math.min(100, Math.round(creating.sent * 100)),
                    }
                }
                backLabel={step === 'upload' || step === 'choose' ? 'Cancel' : 'Back'}
                onBack={back}
                backDisabled={!!creating}
                nextLabel={step === 'review' ? 'Create agent' : 'Continue'}
                onNext={next}
                nextDisabled={!!creating}
                busy={!!creating}
            />
            {discard}
        </PageFrame>
    )
}

/** "Brings 42 memories, 3 connections and 64 schedules". */
function brings(plan: ImportPlan, decisions: ImportDecisions): string {
    const many = (n: number, one: string, more = `${one}s`) => (n > 0 ? [`${count(n)} ${n === 1 ? one : more}`] : [])
    const part = (p: 'memories' | 'artifacts' | 'history') => (decisions.parts.includes(p) ? (plan.parts[p]?.count ?? 0) : 0)
    const list = [
        ...many(part('memories'), 'memory', 'memories'),
        ...many(part('artifacts'), 'file'),
        ...many(part('history'), 'conversation'),
        ...many(decisions.integrations.length, 'connection'),
        ...many(decisions.schedules.length, 'schedule'),
        ...many(decisions.triggers.length, 'trigger'),
    ]
    if (list.length === 0) return 'Brings its settings only'
    return `Brings ${list.length === 1 ? list[0] : `${list.slice(0, -1).join(', ')} and ${list[list.length - 1]}`}`
}
