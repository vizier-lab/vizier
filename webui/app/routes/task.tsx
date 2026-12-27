import { Button, EntryList, EntryRow, LoadMore, Skeleton, Status, Switch } from '@vizier/design'
import { useCallback, useEffect, useRef, useState } from 'react'
import { useNavigate, useParams, useSearchParams } from 'react-router'
import { ApiError } from '../api/client'
import { deleteTask, getTask, runHistory, taskRuns, updateTask, type Task, type TaskRun } from '../api/endpoints/tasks'
import { describeCron } from '../lib/cron'
import { useCarry, useReturnTo } from '../lib/returnTo'
import { absoluteTime } from '../lib/format'
import { replyText } from '../lib/messages'
import { isCron, personName, requesterText, runDuration, toInput } from '../lib/tasks'
import { DeleteSection, PageEmpty, Section, Sections } from '../screens/shared/Entries'
import { ConfirmDialog } from '../screens/shared/ConfirmDialog'
import { Markdown } from '../screens/shared/Markdown'
import { PageFrame } from '../screens/shared/PageFrame'
import { toast } from '../stores/toasts'
import { useAgentAllows } from '../lib/access'
import { getCleanup } from '../api/endpoints/cleanup'
import { runsWereCleaned } from '../lib/cleanup'
import { useSession } from '../stores/session'

/** One task: what its last run answered, the runs before it, what it asks and when. */
export default function TaskPage() {
    const { agentId = '', slug = '' } = useParams()
    const writes = useAgentAllows(agentId, 'manage_tasks')
    const navigate = useNavigate()
    const carry = useCarry()
    const returnTo = useReturnTo(`/${agentId}/tasks`)
    const [params, setParams] = useSearchParams()
    const [task, setTask] = useState<Task | null>(null)
    const [missing, setMissing] = useState(false)
    const [runs, setRuns] = useState<TaskRun[]>([])
    const [more, setMore] = useState(false)
    const [loading, setLoading] = useState(true)
    const [deleting, setDeleting] = useState(false)
    const [answer, setAnswer] = useState<string | null | undefined>(undefined)
    const seesCleanup = useSession((st) => st.can('settings:cleanup'))
    const [keepDays, setKeepDays] = useState<number | null>()

    // Only people who see the cleanup settings can learn the period; others get no note.
    useEffect(() => {
        if (seesCleanup) getCleanup().then((c) => setKeepDays(c.settings.conversations), () => setKeepDays(null))
    }, [seesCleanup])

    useEffect(() => {
        getTask(agentId, slug).then(setTask, (e) => {
            if (e instanceof ApiError && e.status === 404) setMissing(true)
            else toast.error("Couldn't load the task", e instanceof Error ? e.message : undefined)
        })
    }, [agentId, slug])

    const load = useCallback(
        async (after?: TaskRun) => {
            setLoading(true)
            try {
                const page = await taskRuns(agentId, slug, after)
                setRuns((r) => (after ? [...r, ...page.runs] : page.runs))
                setMore(page.has_more)
            } catch {
                /* the page says nothing of runs rather than failing */
            } finally {
                setLoading(false)
            }
        },
        [agentId, slug]
    )
    useEffect(() => void load(), [load])

    // The run being read: the one asked for, else the latest.
    const runRef = useRef<HTMLDivElement>(null)
    const asked = params.get('run')
    const open = runs.find((r) => r.run_id === asked) ?? runs[0] ?? null
    useEffect(() => {
        if (!open) return
        setAnswer(undefined)
        let live = true
        runHistory(agentId, slug, open.run_id)
            .then((entries) => {
                if (!live) return
                const last = [...entries].reverse().find((e) => e.content.Response && replyText(e.content.Response.content))
                setAnswer(last ? replyText(last.content.Response!.content) : null)
            })
            .catch(() => live && setAnswer(null))
        return () => {
            live = false
        }
    }, [open, agentId, slug])

    const toggle = async (on: boolean) => {
        if (!task) return
        try {
            await updateTask(agentId, slug, toInput(task, { is_active: on }))
            setTask(await getTask(agentId, slug))
        } catch (e) {
            toast.error("Couldn't change the task", e instanceof Error ? e.message : undefined)
        }
    }

    const remove = async () => {
        try {
            await deleteTask(agentId, slug)
            toast.success('Task deleted')
            navigate(returnTo)
        } catch (e) {
            setDeleting(false)
            toast.error("Couldn't delete the task", e instanceof Error ? e.message : undefined)
        }
    }

    const back = { href: returnTo, label: 'Schedule' }
    if (missing) {
        return (
            <PageFrame title={slug} back={back}>
                <PageEmpty kind="error" title="This task isn’t there" message="It may have been deleted. Every task is listed on Schedule." />
            </PageFrame>
        )
    }

    return (
        <PageFrame
            width="column"
            back={back}
            title={task?.title ?? slug}
            actions={
                task &&
                writes && (
                    <>
                        <label className="flex items-center gap-8 type-ui text-muted">
                            <Switch checked={task.is_active} aria-label="Active" onCheckedChange={(on) => void toggle(on)} />
                            {task.is_active ? 'Active' : 'Paused'}
                        </label>
                        <Button icon="pencil" onClick={() => navigate(`/${agentId}/tasks/${encodeURIComponent(slug)}/edit`, { state: carry })}>
                            Edit
                        </Button>
                    </>
                )
            }
        >
            {!task ? (
                <Skeleton variant="prose" />
            ) : (
                <>
                    <Sections>
                        {open && (
                            <div ref={runRef} className="scroll-mt-24">
                                <Section title={open === runs[0] ? 'Last run' : 'Run'} description={`${absoluteTime(open.ran_at)}${open.finished_at ? `, ${runDuration(open)}` : ''}`}>
                                    {open.state === 'interrupted' && <p className="type-ui text-failed-text">It was cut off before it finished.</p>}
                                    {open.state === 'running' && <Status state="running" font="sans" />}
                                    {answer === undefined ? (
                                        <Skeleton variant="lines" lines={4} />
                                    ) : answer ? (
                                        <Markdown size="document" entities={agentId}>{answer}</Markdown>
                                    ) : (
                                        open.state !== 'running' && <p className="type-ui text-muted">This run answered nothing.</p>
                                    )}
                                </Section>
                            </div>
                        )}
                        {runs.length > 0 && (
                            <Section title="Runs">
                                <EntryList aria-label="Runs">
                                    {runs.map((r) => {
                                        const wrong = r.state === 'interrupted' ? 'Cut off' : r.state === 'no_response' ? 'No answer' : undefined
                                        return (
                                            <EntryRow
                                                key={r.id}
                                                name={absoluteTime(r.ran_at)}
                                                fact={wrong ?? (r.state === 'running' ? 'Running' : runDuration(r))}
                                                tone={wrong && 'failed'}
                                                selected={open?.id === r.id}
                                                onSelect={() => {
                                                    setParams({ run: r.run_id }, { replace: true, state: carry })
                                                    runRef.current?.scrollIntoView({ behavior: 'smooth', block: 'start' })
                                                }}
                                            />
                                        )
                                    })}
                                </EntryList>
                                {more && <LoadMore label="Show older" loading={loading} onLoad={() => void load(runs[runs.length - 1])} className="justify-start! pb-0!" />}
                                {!more && task && runsWereCleaned(task.timestamp, runs[runs.length - 1].ran_at, keepDays) && <p className="type-small text-faint">Older runs were cleaned up</p>}
                            </Section>
                        )}
                        <Section title="What it does">
                            <Markdown size="document">{task.instruction}</Markdown>
                        </Section>
                        <Section title="When">
                            <div className="flex flex-col gap-4">
                                <When task={task} />
                                <p className="type-small text-faint">{[!task.is_active ? 'Paused.' : task.next_run ? `Next ${absoluteTime(task.next_run)}.` : 'It has no next run.', runs.length === 0 && !loading && 'It hasn’t run yet.', `Asked for by ${'user' in task.requester ? personName(task.requester.user) : requesterText(task.requester)}.`].filter(Boolean).join(' ')}</p>
                            </div>
                        </Section>
                        {writes && <DeleteSection what="Its schedule and run history go with it." onClick={() => setDeleting(true)}>Delete task</DeleteSection>}
                    </Sections>
                </>
            )}

            <ConfirmDialog
                open={deleting}
                title={`Delete ${task?.title ?? 'task'}?`}
                removes={['The task and its schedule', 'Its run history']}
                confirmLabel="Delete task"
                onConfirm={() => void remove()}
                onCancel={() => setDeleting(false)}
            />
        </PageFrame>
    )
}

/** The schedule in words; one that has none is shown as it is written. */
function When({ task }: { task: Task }) {
    if (!isCron(task.schedule)) return <p className="type-ui text-fg">Once, {absoluteTime(task.schedule.OneTimeTask)}</p>
    const words = describeCron(task.schedule.CronTask)
    return words ? <p className="type-ui text-fg" title={task.schedule.CronTask}>{words}</p> : <p className="type-code text-fg">{task.schedule.CronTask}</p>
}
