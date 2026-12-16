import { EntryRow, IconButton, MonthGrid, type MonthGridDay } from '@vizier/design'
import { useMemo } from 'react'
import { Link } from 'react-router'
import type { Task } from '../../api/endpoints/tasks'
import { useHere } from '../../lib/returnTo'
import { addMonths, clock, dailyTask, dayKey, dayView, monthGrid, parseDayKey, startOfDay, type DayChip, type Moment } from '../../lib/schedule'
import { isCron } from '../../lib/tasks'
import { Group, Section, Sections, useGo } from '../shared/Entries'
import { stateWords, taskHref, wentWrong } from './helpers'

const WEEKDAYS = ['Mon', 'Tue', 'Wed', 'Thu', 'Fri', 'Sat', 'Sun']
const monthTitle = new Intl.DateTimeFormat('en-US', { month: 'long', year: 'numeric' })
const dayTitle = new Intl.DateTimeFormat('en-US', { weekday: 'long', day: 'numeric', month: 'long' })
const shortDay = new Intl.DateTimeFormat('en-US', { weekday: 'long', day: 'numeric' })

/** Names a day has room for. */
const FIT = 3
/** More daily tasks than this are counted above the month instead of named. */
const NAMED = 6

type Props = { agentId: string; tasks: Task[]; now: Date; date: string | null; onDate: (key: string | null) => void }

/**
 * A month of what runs, and the runs of the day that is picked. Tasks that run on every day or
 * weekday are said once above the month: drawn on each day they would hide everything else.
 */
export function ScheduleMonth({ agentId, tasks, now, date, onDate }: Props) {
    const day = parseDayKey(date) ?? startOfDay(now)
    const active = useMemo(() => tasks.filter((t) => t.is_active), [tasks])
    const daily = active.filter((t) => dailyTask(t) !== null)
    const weeks = useMemo(() => monthGrid(active.filter((t) => dailyTask(t) === null), day, now), [active, dayKey(day), now]) // eslint-disable-line react-hooks/exhaustive-deps

    const grid: MonthGridDay[][] = weeks.map((week) =>
        week.map((d) => {
            const chips = d.outside ? [] : d.chips
            // A crowded day names only what stands out: a run that went wrong, and what happens once.
            const named = chips.length <= FIT ? chips : chips.filter((c) => wentWrong(c.state) || !isCron(c.task.schedule)).sort((a, b) => Number(wentWrong(b.state)) - Number(wentWrong(a.state))).slice(0, FIT - 1)
            return {
                key: d.key,
                day: d.date.getDate(),
                today: d.key === dayKey(now),
                selected: d.key === dayKey(day),
                outside: d.outside,
                name: `${dayTitle.format(d.date)}${chips.length ? `, ${chips.length} ${chips.length === 1 ? 'task' : 'tasks'}` : ''}`,
                entries: named.map((c) => ({ key: c.key, title: c.task.title, tone: toneOf(c) })),
                more: chips.length - named.length || undefined,
            }
        })
    )

    // Today is picked when the month on screen is this one, else its first day.
    const step = (by: number) => {
        const next = addMonths(day, by)
        const current = next.getFullYear() === now.getFullYear() && next.getMonth() === now.getMonth()
        onDate(current ? null : dayKey(next))
    }

    return (
        <>
            <div className="flex items-center gap-4 pb-16">
                <IconButton variant="ghost" icon="chevron-left" aria-label="Previous month" onClick={() => step(-1)} />
                <IconButton variant="ghost" icon="chevron-right" aria-label="Next month" onClick={() => step(1)} />
                <h2 className="pl-4 type-body-strong text-fg">{monthTitle.format(day)}</h2>
            </div>
            {daily.length > 0 && <Daily agentId={agentId} tasks={daily} />}
            <MonthGrid label={monthTitle.format(day)} weekdays={WEEKDAYS} weeks={grid} onSelectDay={(key) => onDate(key === dayKey(now) ? null : key)} />
            <Sections>
                <Section title={shortDay.format(day)} description={dayKey(day) === dayKey(now) ? 'Today' : undefined}>
                    <DayRuns agentId={agentId} tasks={active} day={day} now={now} />
                </Section>
            </Sections>
        </>
    )
}

const toneOf = (c: DayChip) => (wentWrong(c.state) ? 'failed' : c.kind === 'single' && c.state !== 'upcoming' && c.state !== 'running' ? 'past' : undefined)

function Daily({ agentId, tasks }: { agentId: string; tasks: Task[] }) {
    const here = useHere()
    const groups = (['weekday', 'day'] as const).map((kind) => ({ kind, words: kind === 'day' ? 'every day' : 'every weekday', items: tasks.filter((t) => dailyTask(t) === kind) })).filter((g) => g.items.length > 0)
    const link = 'type-small-medium text-fg underline-offset-2 hover:underline'
    return (
        <div className="flex flex-wrap gap-x-20 gap-y-4 pb-20 type-small text-muted">
            {tasks.length > NAMED ? (
                <span>
                    Not shown on each day:{' '}
                    {groups.map((g, i) => (
                        <span key={g.kind}>
                            {i > 0 && ' and '}
                            <Link to={`/${agentId}/tasks?all=${g.kind}`} state={here} className={link}>
                                {g.items.length} {g.items.length === 1 ? 'task' : 'tasks'} {g.words}
                            </Link>
                        </span>
                    ))}
                </span>
            ) : (
                groups.map((g) => (
                    <span key={g.kind}>
                        <span className="first-letter:uppercase inline-block">{g.words}</span>:{' '}
                        {g.items.map((t, i) => (
                            <span key={t.slug}>
                                {i > 0 && ', '}
                                <Link to={taskHref(agentId, t)} state={here} className={link}>
                                    {t.title}
                                </Link>
                            </span>
                        ))}
                    </span>
                ))
            )}
        </div>
    )
}

type Run = { key: string; lead: string; task: Task; moment?: Moment; fact?: string }

/** What runs on one day, in order. A task that runs all day long is one row with its count. */
function DayRuns({ agentId, tasks, day, now }: { agentId: string; tasks: Task[]; day: Date; now: Date }) {
    const go = useGo()
    const { blocks, repeats } = dayView(tasks, day, now)
    const runs: Run[] = [
        ...repeats.filter((r) => r.dense).map((r) => ({ key: r.task.slug, lead: 'All day', task: r.task, fact: `${r.moments.length}${r.capped ? '+' : ''} times` })),
        ...[...blocks].sort((a, b) => a.at.getTime() - b.at.getTime()).map((m) => ({ key: `${m.task.slug}@${m.at.toISOString()}`, lead: clock(m.at), task: m.task, moment: m, fact: stateWords(m.state) })),
    ]
    if (runs.length === 0) {
        return <p className="type-ui text-muted">{day < startOfDay(now) ? 'No run to show. The calendar keeps each task’s latest run; the older ones are on the task.' : 'Nothing runs on this day.'}</p>
    }
    return (
        <Group
            key={dayKey(day)}
            label={`Runs on ${dayTitle.format(day)}`}
            items={runs}
            render={(r) => (
                <EntryRow
                    key={r.key}
                    lead={<span className="w-64">{r.lead}</span>}
                    name={r.task.title}
                    fact={r.fact}
                    tone={r.moment && wentWrong(r.moment.state) ? 'failed' : undefined}
                    {...go(taskHref(agentId, r.task, r.moment?.state))}
                />
            )}
        />
    )
}
