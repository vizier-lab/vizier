import { Button, EmptyState, Notice, Skeleton, StepBar } from '@vizier/design'
import { useCallback, useEffect, useRef, useState } from 'react'
import { useNavigate, useParams, useSearchParams } from 'react-router'
import { ApiError } from '../api/client'
import { exportSummary, saveExport, type ExportSelection, type ExportSummary, type GoneItem } from '../api/endpoints/agentFile'
import { canEditAgent } from '../lib/access'
import { exportFile, goneNames, isExportGroup, itemsOf, keepExisting, pick, pickedOf, selectionOf, startingChoice } from '../lib/exportChoice'
import { bytes } from '../lib/format'
import { useReturnTo } from '../lib/returnTo'
import { GroupList, PickAll } from '../screens/agents/export/GroupList'
import { GROUPS, pickItems } from '../screens/agents/export/groups'
import { ConnectionSettings, MemoryList } from '../screens/agents/export/Lists'
import { Overview, type ExportList } from '../screens/agents/export/Overview'
import { useListView } from '../screens/shared/Entries'
import { PageFrame } from '../screens/shared/PageFrame'
import { useAgents } from '../stores/agents'
import { toast } from '../stores/toasts'

const FOOT = 'mt-auto -mb-20 sm:-mb-24'

const messageOf = (e: unknown) => (e instanceof Error && e.message ? e.message : 'The server didn’t say why.')

/** Another agent starts over: nothing chosen for one is kept for the next. */
export default function AgentExport() {
    const { agentId = '' } = useParams()
    return <ExportPage key={agentId} agentId={agentId} />
}

/** What goes into the agent's file, on one screen with one press. The file's type follows from the choice. */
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
    /** The save under way, which Cancel calls off. */
    const saving = useRef<AbortController>(undefined)
    const [packing, setPacking] = useState(false)
    /** The last save, until the choice is changed. */
    const [saved, setSaved] = useState<{ name: string; folder?: string }>()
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
        setSaved(undefined)
        setRefused(undefined)
        setGone(undefined)
    }

    const file = exportFile(agentId, name, choice, summary)
    const open = params.get('open')
    const close = () => setParams({})
    const done = <StepBar className={FOOT} message={<><span className="type-code text-fg">{file.name}</span>, about {bytes(file.bytes)}</>} backLabel="Done" onBack={close} />
    const toOverview = { href: `/${agentId}/export`, label: 'Export' }

    if (open === 'memory')
        return (
            <PageFrame title="Memory and files" width="column" back={toOverview}>
                <MemoryList agentName={name} summary={summary} choice={choice} onChoice={update} />
                {done}
            </PageFrame>
        )
    if (isExportGroup(open) && itemsOf(summary, open).length > 0) {
        const list = {
            items: pickItems(open, itemsOf(summary, open)),
            picked: pickedOf(choice, open),
            onPick: (ids: string[], on: boolean) => update(pick(choice, open, ids, on)),
            view,
        }
        return (
            <PageFrame title={GROUPS[open].title} width="column" back={toOverview} actions={<PickAll {...list} />}>
                <GroupList {...list} noun={GROUPS[open].noun[1]} />
                {open !== 'schedules' && open !== 'triggers' && <ConnectionSettings summary={summary} choice={choice} onChoice={update} />}
                {done}
            </PageFrame>
        )
    }

    const save = async () => {
        if (saving.current) return
        const stop = (saving.current = new AbortController())
        setPacking(true)
        setSaved(undefined)
        setRefused(undefined)
        setGone(undefined)
        try {
            const result = await saveExport(agentId, file.name, selectionOf(choice), stop.signal)
            if (result.status === 'saved') setSaved({ name: file.name, folder: result.folder })
        } catch (e) {
            if (stop.signal.aborted) return
            if (e instanceof ApiError && e.code === 'export_items_gone') {
                setGone(goneNames((e.data as { items?: GoneItem[] } | undefined)?.items ?? [], summary))
                await load()
            } else {
                setRefused(messageOf(e))
                // The page that would say so may be gone.
                if (window.location.pathname !== `/${agentId}/export`) toast.error(`Couldn’t export ${name}`, messageOf(e))
            }
        } finally {
            saving.current = undefined
            setPacking(false)
        }
    }

    const message = (
        <>
            <span className="type-code text-fg">{file.name}</span>, about {bytes(file.bytes)}
        </>
    )
    return (
        <PageFrame title="Export" width="column">
            {saved && (
                <Notice icon="check" title={`Saved ${saved.name} to ${saved.folder ?? 'your downloads'}`} className="mt-20">
                    Keys aren’t in it. Whoever imports it adds their own.
                </Notice>
            )}
            {gone && (
                <Notice tone="retrying" icon="alert" title={gone.length === 1 ? `${gone[0]} is gone` : `${gone.length} items are gone`} className="mt-20">
                    {gone.length === 1 ? 'It was' : `${gone.join(', ')} were`} removed from {name} after this page opened, so nothing was saved. The rest of your choice is kept.
                </Notice>
            )}
            {/* What the page says is what is being saved, so it can't be changed meanwhile. */}
            <div className="flex min-w-0 flex-col" inert={packing}>
                <Overview agentName={name} summary={summary} choice={choice} onOpen={(list: ExportList) => setParams({ open: list })} />
            </div>
            {saved ? (
                <StepBar className={FOOT} message={message} backLabel="Export again" onBack={() => setSaved(undefined)} nextLabel="Done" onNext={() => navigate(back)} />
            ) : (
                <StepBar
                    className={FOOT}
                    message={refused ? undefined : message}
                    progress={packing ? { label: `Putting ${file.name} together…`, value: null } : undefined}
                    error={refused ? `Couldn’t save ${file.name}. ${refused}` : undefined}
                    backLabel="Cancel"
                    onBack={() => (packing ? saving.current?.abort() : navigate(back))}
                    nextLabel={refused ? 'Try again' : 'Export'}
                    nextIcon={refused ? undefined : 'upload'}
                    onNext={() => void save()}
                    nextDisabled={packing}
                    busy={packing}
                />
            )}
            <span role="status" className="sr-only">
                {saved ? `Saved ${saved.name}` : ''}
            </span>
        </PageFrame>
    )
}
