import { Button, EmptyState, Notice, Skeleton, StepBar } from '@vizier/design'
import { useCallback, useEffect, useState } from 'react'
import { useNavigate, useParams, useSearchParams } from 'react-router'
import { ApiError } from '../api/client'
import { exportSummary, saveExport, type ExportSelection, type ExportSummary, type GoneItem } from '../api/endpoints/agentFile'
import { canEditAgent } from '../lib/access'
import { exportFile, goneNames, isExportGroup, itemsOf, keepExisting, pick, pickedOf, selectionOf, startingChoice, type ExportGroup } from '../lib/exportChoice'
import { bytes } from '../lib/format'
import { useReturnTo } from '../lib/returnTo'
import { AutomationStep } from '../screens/agents/export/AutomationStep'
import { ConnectionsStep } from '../screens/agents/export/ConnectionsStep'
import { GroupList, PickAll } from '../screens/agents/export/GroupList'
import { GROUPS, pickItems } from '../screens/agents/export/groups'
import { MemoryStep } from '../screens/agents/export/MemoryStep'
import { ReviewStep } from '../screens/agents/export/ReviewStep'
import { Steps } from '../screens/agents/Steps'
import { useListView } from '../screens/shared/Entries'
import { PageFrame } from '../screens/shared/PageFrame'
import { useAgents } from '../stores/agents'
import { toast } from '../stores/toasts'

const STEPS = [
    { value: 'memory', label: 'Memory and files' },
    { value: 'connections', label: 'Connections' },
    { value: 'automation', label: 'Automation' },
    { value: 'review', label: 'Review' },
] as const
type Step = (typeof STEPS)[number]['value']

const messageOf = (e: unknown) => (e instanceof Error && e.message ? e.message : 'The server didn’t say why.')

/** Another agent starts over: nothing chosen for one is kept for the next. */
export default function AgentExport() {
    const { agentId = '' } = useParams()
    return <ExportPage key={agentId} agentId={agentId} />
}

/** What goes into the agent's file, chosen in four steps. The file's type follows from the choice. */
function ExportPage({ agentId }: { agentId: string }) {
    const navigate = useNavigate()
    const [params, setParams] = useSearchParams()
    const agent = useAgents((s) => s.agents.find((a) => a.agent_id === agentId))
    // Kept from when the page opened: moving between steps leaves the navigation state behind.
    const [back] = useState(useReturnTo(`/${agentId}/config`))
    const view = useListView()

    const [summary, setSummary] = useState<ExportSummary>()
    const [choice, setChoice] = useState<ExportSelection>()
    const [failed, setFailed] = useState<{ refused: boolean; reason: string }>()
    const [packing, setPacking] = useState(false)
    const [refused, setRefused] = useState<string>()
    const [gone, setGone] = useState<string[]>()

    const barred = !!agent && !canEditAgent(agent)
    const load = useCallback(async () => {
        try {
            const next = await exportSummary(agentId)
            setSummary(next)
            setChoice((c) => (c ? keepExisting(c, next) : startingChoice(next)))
            setFailed(undefined)
        } catch (e) {
            setFailed({ refused: e instanceof ApiError && e.status === 403, reason: messageOf(e) })
        }
    }, [agentId])
    useEffect(() => {
        if (!barred) void load()
    }, [load, barred])

    const asked = params.get('step')
    const step: Step = STEPS.find((s) => s.value === asked)?.value ?? 'memory'
    const at = STEPS.findIndex((s) => s.value === step)
    const go = (next: Step) => setParams({ step: next })
    const name = agent?.name ?? agentId

    if (barred || failed?.refused)
        return (
            <PageFrame title="Export" width="column">
                <EmptyState title="You can’t export this agent" message="Only people who may change its settings can." className="my-auto border-transparent!" />
            </PageFrame>
        )
    if (!summary || !choice)
        return (
            <PageFrame title="Export" width="column">
                {failed ? (
                    <Notice tone="failed" title="Couldn’t read what it holds" actions={<Button onClick={() => void load()}>Try again</Button>}>
                        {failed.reason}
                    </Notice>
                ) : (
                    <Skeleton variant="lines" lines={5} />
                )}
            </PageFrame>
        )

    const update = (next: ExportSelection) => {
        setChoice(next)
        setRefused(undefined)
        setGone(undefined)
    }

    const group = params.get('all')
    if (isExportGroup(group) && itemsOf(summary, group).length > 0) {
        const list = {
            items: pickItems(group, itemsOf(summary, group)),
            picked: pickedOf(choice, group),
            onPick: (ids: string[], on: boolean) => update(pick(choice, group, ids, on)),
            view,
        }
        return (
            <PageFrame title={GROUPS[group].title} width="column" back={{ href: `/${agentId}/export?step=${step}`, label: 'Export' }} actions={<PickAll {...list} />}>
                <GroupList {...list} noun={GROUPS[group].noun[1]} />
            </PageFrame>
        )
    }

    const file = exportFile(agentId, name, choice, summary)
    const openAll = (all: ExportGroup) => setParams({ step, all })

    const save = async () => {
        if (packing) return
        setPacking(true)
        setRefused(undefined)
        setGone(undefined)
        try {
            await saveExport(agentId, file.name, selectionOf(choice))
        } catch (e) {
            if (e instanceof ApiError && e.code === 'export_items_gone') {
                setGone(goneNames((e.data as { items?: GoneItem[] } | undefined)?.items ?? [], summary))
                await load()
            } else {
                setRefused(messageOf(e))
                // The page that would say so may be gone.
                if (window.location.pathname !== `/${agentId}/export`) toast.error(`Couldn’t export ${name}`, messageOf(e))
            }
        } finally {
            setPacking(false)
        }
    }

    const shared = { summary, choice, onChoice: update }
    return (
        <PageFrame title="Export" width="column">
            <Steps label="Steps of the export" steps={[...STEPS]} step={step} onStep={go} />
            {gone && (
                <Notice tone="retrying" icon="alert" title={gone.length === 1 ? `${gone[0]} is gone` : `${gone.length} items are gone`} className="mt-20">
                    {gone.length === 1 ? 'It was' : `${gone.join(', ')} were`} removed from {name} after this page opened, so nothing was saved. The rest of your choice is kept.
                </Notice>
            )}
            <div className="flex min-w-0 flex-col">
                {step === 'memory' && <MemoryStep agentName={name} {...shared} />}
                {step === 'connections' && <ConnectionsStep {...shared} onOpenAll={openAll} />}
                {step === 'automation' && <AutomationStep {...shared} onOpenAll={openAll} />}
                {step === 'review' && <ReviewStep summary={summary} choice={choice} onStep={go} />}
            </div>
            <StepBar
                className="mt-auto -mb-20 sm:-mb-24"
                message={
                    <>
                        {step === 'review' && 'Saves '}
                        <span className="type-code text-fg">{file.name}</span>, about {bytes(file.bytes)}
                    </>
                }
                progress={packing ? { label: `Putting ${file.name} together…`, value: null } : undefined}
                error={refused}
                backLabel={at === 0 ? 'Cancel' : 'Back'}
                onBack={() => (at === 0 ? navigate(back) : go(STEPS[at - 1].value))}
                nextLabel={step === 'review' ? 'Export' : 'Continue'}
                nextIcon={step === 'review' ? 'download' : undefined}
                onNext={() => (step === 'review' ? void save() : go(STEPS[at + 1].value))}
                nextDisabled={packing}
                busy={packing && step === 'review'}
            />
            <span role="status" className="sr-only">
                {`Saves ${file.name}`}
            </span>
        </PageFrame>
    )
}
