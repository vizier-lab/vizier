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
import { bytes } from '../lib/format'
import { choicesOf, draftOf, modelNotes, requirementOf, setUpOf, startingDecisions, stepOf, useImport, type HeldImport, type ImportDecisions } from '../lib/importDraft'
import { isConnected } from '../lib/mediaProviders'
import { GroupList, PickAll } from '../screens/agents/export/GroupList'
import { GROUPS } from '../screens/agents/export/groups'
import { BesideCard } from '../screens/agents/import/ImportCard'
import { ChooseStep, setupId } from '../screens/agents/import/ChooseStep'
import { importItems, keep, keptOf } from '../screens/agents/import/groups'
import { ReviewStep } from '../screens/agents/import/ReviewStep'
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
const STEPS = [
    { value: 'choose', label: 'What to bring' },
    { value: 'review', label: 'Review' },
] as const
/** The two steps, and the agent's settings, which the review opens. */
type Step = (typeof STEPS)[number]['value'] | 'settings'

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

/** Import: a file sent and checked, then what to bring and a review. Nothing is saved until Create. */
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
    if (held.stage === 'ready') return <ImportPage key={seq} held={held} onLeave={leave} />
    return (
        <PageFrame title="Import agent" width="column">
            <BesideCard stage={held.stage}>
                <UploadStep held={held} onFile={onFile} />
            </BesideCard>
            <StepBar className={BAR} backLabel="Cancel" onBack={leave} />
        </PageFrame>
    )
}

/** Everything after the file was read. */
function ImportPage({ held, onLeave }: { held: Extract<HeldImport, { stage: 'ready' }>; onLeave: () => void }) {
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
    const [tried, setTried] = useState<{ choose?: boolean; settings?: boolean }>({})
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
    const left = Object.keys(setUp.problems).length
    const name = draft.form.name || plan.agent.name

    const asked = params.get('step') as Step | null
    const step: Step = asked === 'settings' ? 'settings' : asked === 'review' && left === 0 ? 'review' : 'choose'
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

    /** Puts the cursor in what a problem on "What to bring" is about. */
    const point = (field: string) => {
        const requirement = requirementOf(plan, field)
        const id = field === 'provider' ? 'import-model' : field.startsWith('collections.') ? 'import-collections' : requirement ? setupId(requirement) : undefined
        requestAnimationFrame(() => {
            const el = id ? document.getElementById(id) : null
            el?.scrollIntoView({ block: 'center', behavior: 'smooth' })
            el?.querySelector<HTMLElement>('input, textarea, button')?.focus({ preventScroll: true })
        })
    }

    const create = useCreate((back, reason, field) => {
        leaving.current = false
        setCreating(undefined)
        setDraft(back)
        setRefused({ reason, field })
        if (!field) return go('review')
        if (stepOf(plan, field) === 'choose') {
            go('choose')
            return point(field)
        }
        go('settings')
        reach(FIELD[field] ?? field)
    })

    const submit = () => {
        const [first] = Object.keys(settings)
        if (first) {
            setTried((t) => ({ ...t, settings: true }))
            go('settings')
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
        if (step === 'settings') return go('review')
        if (step === 'review') return submit()
        if (left === 0) return go('review')
        setTried((t) => ({ ...t, choose: true }))
        point(Object.keys(setUp.problems)[0])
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

    const problems = (shown: boolean | undefined, found: Record<string, string>) => ({ ...(shown ? found : {}), ...refusal })

    return (
        <PageFrame
            title={step === 'settings' ? `${name}’s settings` : `Import ${name}`}
            width="column"
            back={step === 'settings' ? { href: `${IMPORT_PATH}?step=review`, label: 'Review' } : undefined}
        >
            {step !== 'settings' && (
                <Steps label="Steps of the import" steps={STEPS.map((s) => ({ ...s, disabled: (s.value === 'review' && left > 0) || !!creating }))} step={step} onStep={go} />
            )}
            {refused && (
                <Notice tone="failed" title={`${name} wasn’t imported`} className="mt-20">
                    {refused.reason.replace(/[.\s]*$/, '')}. Nothing was changed.
                </Notice>
            )}
            {/* What the page says is what is being sent, so it can't be changed meanwhile. */}
            <div className="flex min-w-0 flex-col" inert={!!creating}>
                {step === 'choose' && (
                    <BesideCard stage="ready" form={draft.form} facts={draftFacts(draft)} arriving={!arrived} onArrived={() => setArrived(true)}>
                        <ChooseStep
                            agentName={name}
                            plan={plan}
                            setUp={setUp}
                            kinds={kinds}
                            draft={draft}
                            onDraft={edit(setDraft)}
                            decisions={decisions}
                            onDecisions={edit(setDecisions)}
                            problems={problems(tried.choose, setUp.problems)}
                            onOpenAll={(all: ExportGroup) => setParams({ step: 'choose', all })}
                        />
                    </BesideCard>
                )}
                {step === 'review' && (
                    <BesideCard stage="ready" form={draft.form} facts={draftFacts(draft)}>
                        <ReviewStep plan={plan} draft={draft} decisions={decisions} notes={notes} onChoose={() => go('choose')} onSettings={() => go('settings')} />
                    </BesideCard>
                )}
                {step === 'settings' && (
                    <AgentSettings
                        mode="create"
                        importing
                        modelNote={notes.map((note) => <span key={note} className="block">{note}</span>)}
                        draft={draft}
                        onDraft={edit(setDraft)}
                        errors={problems(tried.settings, settings)}
                        maySelfManage={maySelfManage(permissions)}
                        permissions={permissions}
                        reveal={reveal}
                    />
                )}
            </div>
            <StepBar
                className={BAR}
                message={
                    step === 'choose' ? (
                        left === 0 ? 'Everything is set up' : `${left} left to set up`
                    ) : step === 'review' ? (
                        'Creates a new agent'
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
                backLabel={step === 'choose' ? 'Cancel' : 'Back'}
                onBack={() => (step === 'choose' ? onLeave() : go(step === 'settings' ? 'review' : 'choose'))}
                backDisabled={!!creating}
                nextLabel={step === 'review' ? 'Create agent' : step === 'settings' ? 'Done' : 'Continue'}
                onNext={next}
                nextDisabled={!!creating}
                busy={!!creating}
            />
            {discard}
        </PageFrame>
    )
}
