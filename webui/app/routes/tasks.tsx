import { Button, FilterTabs, Skeleton } from '@vizier/design'
import { useCallback, useEffect, useState } from 'react'
import { useNavigate, useParams, useSearchParams } from 'react-router'
import { listAllTasks, updateTask, type Task } from '../api/endpoints/tasks'
import { useAgentAllows } from '../lib/access'
import { useHere, useReturnTo } from '../lib/returnTo'
import { parseDayKey } from '../lib/schedule'
import { toInput } from '../lib/tasks'
import { zoned } from '../lib/timezone'
import { ScheduleList, groupTitle } from '../screens/schedule/ScheduleList'
import { ScheduleMonth } from '../screens/schedule/ScheduleMonth'
import { PageEmpty, useListView } from '../screens/shared/Entries'
import { PageFrame } from '../screens/shared/PageFrame'
import { toast } from '../stores/toasts'

type View = 'list' | 'calendar'

/** An agent's tasks, as an agenda or on a month. The view and the day are in the URL. */
export default function Schedule() {
    const { agentId = '' } = useParams()
    const navigate = useNavigate()
    const here = useHere()
    const writes = useAgentAllows(agentId, 'manage_tasks')
    const [params, setParams] = useSearchParams()
    const list = useListView()
    const [tasks, setTasks] = useState<Task[] | null>(null)
    const [error, setError] = useState<Error | null>(null)
    const [now, setNow] = useState(() => zoned(new Date()))

    const load = useCallback(
        (signal?: AbortSignal) =>
            listAllTasks(agentId, signal).then(
                (t) => {
                    setTasks(t)
                    setError(null)
                },
                (e) => {
                    if (e?.name !== 'AbortError') setError(e)
                }
            ),
        [agentId]
    )
    useEffect(() => {
        const ctl = new AbortController()
        setTasks(null)
        void load(ctl.signal)
        return () => ctl.abort()
    }, [load])

    // What counts as today, and as still ahead, moves once a minute.
    useEffect(() => {
        const id = setInterval(() => setNow(zoned(new Date())), 60_000)
        return () => clearInterval(id)
    }, [])

    const toggle = async (task: Task, on: boolean) => {
        try {
            await updateTask(agentId, task.slug, toInput(task, { is_active: on }))
            await load()
        } catch (e) {
            toast.error("Couldn't change the task", e instanceof Error ? e.message : undefined)
        }
    }

    const date = parseDayKey(params.get('date')) ? params.get('date') : null
    // A link that only names a day means the calendar.
    const view: View = params.get('view') === 'calendar' || (date && params.get('view') !== 'list') ? 'calendar' : 'list'
    const show = (next: Record<string, string | null>) =>
        setParams(Object.fromEntries(Object.entries(next).filter((e): e is [string, string] => e[1] !== null)), { replace: true })

    const up = useReturnTo(`/${agentId}/tasks`)
    const group = groupTitle(list.all)
    const create = () => navigate(`/${agentId}/tasks/new/edit`, { state: here })
    const add = writes && (
        <Button variant="primary" icon="plus" onClick={create}>
            New task
        </Button>
    )
    const empty = tasks?.length === 0

    return (
        <PageFrame
            title={group ?? 'Schedule'}
            back={group ? { href: up, label: 'Schedule' } : undefined}
            width={view === 'calendar' && !group ? 'gallery' : 'column'}
            actions={
                !group && (
                    <>
                        {!empty && (
                            <FilterTabs
                                aria-label="Show as"
                                value={view}
                                onChange={(v) => show({ view: v === 'calendar' ? v : null })}
                                options={[
                                    { value: 'list', label: 'List' },
                                    { value: 'calendar', label: 'Calendar' },
                                ]}
                            />
                        )}
                        {!empty && add}
                    </>
                )
            }
        >
            {error && !tasks ? (
                <PageEmpty kind="error" title="Couldn’t load the schedule" message={error.message} action={<Button onClick={() => void load()}>Retry</Button>} />
            ) : !tasks ? (
                <Skeleton variant="sections" />
            ) : empty ? (
                <PageEmpty kind="empty" icon="calendar" title="No tasks scheduled" message="A task is an instruction the agent carries out on a schedule, or once." action={add || undefined} />
            ) : view === 'calendar' && !group ? (
                <ScheduleMonth agentId={agentId} tasks={tasks} now={now} date={date} onDate={(d) => show({ view: 'calendar', date: d })} />
            ) : (
                <ScheduleList agentId={agentId} tasks={tasks} now={now} view={list} writes={writes} onToggle={(t, on) => void toggle(t, on)} />
            )}
        </PageFrame>
    )
}
