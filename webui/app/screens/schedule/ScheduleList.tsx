import { EntryRow, Switch } from '@vizier/design'
import type { Task } from '../../api/endpoints/tasks'
import { agendaGroup, agendaTime, bySoonest, dailyTask, howOften, trouble, type AgendaGroup } from '../../lib/schedule'
import { count } from '../../lib/format'
import { FindBar, FoldedGroup, Group, PagedGroup, Section, Sections, hit, useGo, type ListView } from '../shared/Entries'
import { taskHref } from './helpers'

/** More tasks than this and the list leads with what failed, and folds what rarely changes. */
const CROWDED = 20

const TITLES: Record<AgendaGroup, string> = { today: 'Today', week: 'This week', later: 'Later', done: 'Done', paused: 'Paused' }
const GROUPS = Object.keys(TITLES) as AgendaGroup[]

/** The groups with a page of their own, named by the URL's `all`. */
const PAGES: Record<string, { title: string; has: (t: Task, now: Date) => boolean }> = {
    ...Object.fromEntries(GROUPS.map((g) => [g, { title: TITLES[g], has: (t: Task, now: Date) => agendaGroup(t, now) === g }])),
    failed: { title: 'Needs a look', has: (t) => t.is_active && trouble(t) !== null },
    daily: { title: 'Daily', has: (t) => dailyTask(t) !== null },
    day: { title: 'Every day', has: (t) => dailyTask(t) === 'day' },
    weekday: { title: 'Every weekday', has: (t) => dailyTask(t) === 'weekday' },
}

/** The title of the group the URL asks for, when it asks for one. */
export const groupTitle = (all: string | null) => (all ? PAGES[all]?.title : undefined)

type Props = { agentId: string; tasks: Task[]; now: Date; view: ListView; writes: boolean; onToggle: (task: Task, on: boolean) => void }

/** The tasks as an agenda: what runs today, this week, later, and what is paused. */
export function ScheduleList({ agentId, tasks, now, view, writes, onToggle }: Props) {
    const go = useGo()
    const here = `/${agentId}/tasks`
    const sorted = [...tasks].sort(bySoonest)

    const row = (t: Task, plain = false) => {
        const wrong = t.is_active ? trouble(t) : null
        return (
            <EntryRow
                key={t.slug}
                lead={<span className="w-64">{agendaTime(t, now)}</span>}
                name={t.title}
                fact={wrong && !plain ? wrong : howOften(t)}
                tone={wrong && !plain ? 'failed' : undefined}
                off={!t.is_active}
                action={<Switch checked={t.is_active} disabled={!writes} aria-label={`${t.title} active`} onCheckedChange={(on) => onToggle(t, on)} />}
                {...go(taskHref(agentId, t))}
            />
        )
    }

    const page = view.all ? PAGES[view.all] : undefined
    if (page || view.q) {
        const found = sorted.filter((t) => (!page || page.has(t, now)) && hit(view.q, t.title, t.slug))
        return (
            <>
                <FindBar label={page ? 'Search these tasks' : 'Search tasks'} value={view.q} onValueChange={view.setQ} />
                <PagedGroup label={page?.title ?? 'Tasks found'} items={found} render={(t) => row(t)} page={view.page} onPage={view.setPage} />
            </>
        )
    }

    if (tasks.length <= CROWDED) {
        return (
            <Sections>
                {GROUPS.map((g) => {
                    const items = sorted.filter((t) => agendaGroup(t, now) === g)
                    return items.length > 0 && <Section key={g} title={TITLES[g]}><Group label={TITLES[g]} items={items} render={(t) => row(t)} all={`${here}?all=${g}`} /></Section>
                })}
            </Sections>
        )
    }

    const failed = sorted.filter((t) => PAGES.failed.has(t, now))
    const rest = sorted.filter((t) => !failed.includes(t))
    const daily = rest.filter((t) => dailyTask(t) !== null)
    const of = (g: AgendaGroup) => rest.filter((t) => agendaGroup(t, now) === g && !daily.includes(t))
    const folded: { key: string; title: string; about?: string; items: Task[] }[] = [
        { key: 'later', title: TITLES.later, items: of('later') },
        { key: 'daily', title: 'Daily', about: 'Every day or weekday.', items: daily },
        { key: 'done', title: TITLES.done, items: of('done') },
        { key: 'paused', title: TITLES.paused, items: of('paused') },
    ]
    return (
        <>
            <FindBar label="Search tasks" value={view.q} onValueChange={view.setQ} />
            <Sections>
                {failed.length > 0 && (
                    <Section title="Needs a look" description="The last run didn’t answer.">
                        <Group label="Needs a look" items={failed} render={(t) => row(t, true)} all={`${here}?all=failed`} />
                    </Section>
                )}
                {(['today', 'week'] as const).map((g) => {
                    const items = of(g)
                    return items.length > 0 && <Section key={g} title={TITLES[g]}><Group label={TITLES[g]} items={items} render={(t) => row(t)} /></Section>
                })}
                {folded.map(
                    (f) =>
                        f.items.length > 0 && (
                            <Section key={f.key} title={f.title} description={f.about}>
                                <FoldedGroup summary={f.items.length === 1 ? '1 task' : `${count(f.items.length)} tasks`}>
                                    <Group label={f.title} items={f.items} render={(t) => row(t)} all={`${here}?all=${f.key}`} />
                                </FoldedGroup>
                            </Section>
                        )
                )}
            </Sections>
        </>
    )
}
