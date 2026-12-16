import { wallClockString } from './timezone'
import { describe, expect, it } from 'vitest'
import type { Task, TaskRun } from '../api/endpoints/tasks'
import {
    addDays,
    agendaGroup,
    agendaTime,
    dailyTask,
    dayChips,
    dayKey,
    dayView,
    howOften,
    momentState,
    monthWeeks,
    parseDayKey,
    scheduledAt,
    trouble,
} from './schedule'

const task = (over: Partial<Task> = {}): Task => ({
    slug: 't',
    title: 'T',
    instruction: 'do it',
    requester: { user: 'me' },
    is_active: true,
    schedule: { CronTask: '0 12 * * *' },
    timestamp: '2026-01-01T00:00:00Z',
    last_run: null,
    ...over,
})

const run = (over: Partial<TaskRun> = {}): TaskRun => ({ run_id: 'r', id: 1, ran_at: '2026-10-30T12:00:00', state: 'answered', ...over })

// A wall-clock time, as `zoned` dates are: its browser-local fields are the instance's clock.
const wall = (s: string) => new Date(s)
const fields = (d: Date) => wallClockString(d)

describe('days', () => {
    it('round-trips a day key and refuses a date that is not real', () => {
        expect(dayKey(parseDayKey('2026-10-30')!)).toBe('2026-10-30')
        expect(parseDayKey('2026-02-30')).toBeNull()
        expect(parseDayKey('soon')).toBeNull()
    })

    it('lays a month out in Monday-first weeks that include the neighbouring days', () => {
        const weeks = monthWeeks(new Date(2026, 9, 15))
        expect(weeks).toHaveLength(5)
        expect(dayKey(weeks[0][0])).toBe('2026-09-28')
        expect(dayKey(weeks[4][6])).toBe('2026-11-01')
        expect(weeks.every((w) => w.length === 7)).toBe(true)
    })

    it('adds days by the calendar', () => {
        expect(dayKey(addDays(new Date(2026, 9, 31), 1))).toBe('2026-11-01')
    })
})

describe('scheduledAt', () => {
    it('lists a cron task on the instance clock', () => {
        const { at } = scheduledAt(task(), wall('2026-10-30T00:00:00'), wall('2026-11-01T00:00:00'))
        expect(at.map(fields)).toEqual(['2026-10-30T12:00:00', '2026-10-31T12:00:00'])
    })

    it('includes the first instant of the range and leaves out the last', () => {
        const { at } = scheduledAt(task(), wall('2026-10-30T12:00:00'), wall('2026-10-31T12:00:00'))
        expect(at.map(fields)).toEqual(['2026-10-30T12:00:00'])
    })

    it('puts a one-time task only inside its own range', () => {
        const once = task({ schedule: { OneTimeTask: '2026-10-31T08:30:00' } })
        expect(scheduledAt(once, wall('2026-10-31T00:00:00'), wall('2026-11-01T00:00:00')).at).toHaveLength(1)
        expect(scheduledAt(once, wall('2026-10-30T00:00:00'), wall('2026-10-31T00:00:00')).at).toHaveLength(0)
    })

    it('ignores an expression it cannot read', () => {
        expect(scheduledAt(task({ schedule: { CronTask: 'nonsense' } }), wall('2026-10-30T00:00:00'), wall('2026-11-01T00:00:00')).at).toEqual([])
    })

    it('stops at the cap and says so', () => {
        const every = task({ schedule: { CronTask: '* * * * *' } })
        const r = scheduledAt(every, wall('2026-10-30T00:00:00'), wall('2026-10-31T00:00:00'), 50)
        expect(r.at).toHaveLength(50)
        expect(r.capped).toBe(true)
    })
})

describe('momentState', () => {
    const now = wall('2026-10-30T12:04:00')

    it('takes the state of the run that happened there', () => {
        expect(momentState(task({ last_run: run({ state: 'no_response' }) }), wall('2026-10-30T12:00:00'), now)).toBe('no-response')
        expect(momentState(task({ last_run: run({ state: 'running' }) }), wall('2026-10-30T12:00:00'), now)).toBe('running')
    })

    it('calls an unrecorded past just past, and the future upcoming', () => {
        expect(momentState(task(), wall('2026-10-29T12:00:00'), now)).toBe('past')
        expect(momentState(task(), wall('2026-10-31T12:00:00'), now)).toBe('upcoming')
    })

    it('marks a paused task ahead as paused', () => {
        expect(momentState(task({ is_active: false }), wall('2026-10-31T12:00:00'), now)).toBe('paused')
    })
})

describe('the agenda', () => {
    const now = wall('2026-10-30T12:04:00')
    const group = (over: Partial<Task>) => agendaGroup(task(over), now)
    const time = (over: Partial<Task>) => agendaTime(task(over), now)

    it('groups by when a task runs next', () => {
        expect(group({ next_run: '2026-10-30T18:00:00' })).toBe('today')
        expect(group({ next_run: '2026-10-31T00:00:00' })).toBe('week')
        expect(group({ next_run: '2026-11-05T23:59:00' })).toBe('week')
        expect(group({ next_run: '2026-11-06T00:00:00' })).toBe('later')
        expect(group({})).toBe('done')
        expect(group({ is_active: false, next_run: '2026-10-30T18:00:00' })).toBe('paused')
    })

    it('says when as shortly as the group allows', () => {
        expect(time({ next_run: '2026-10-30T18:00:00' })).toBe('18:00')
        expect(time({ next_run: '2026-11-02T18:00:00' })).toBe('Mon')
        expect(time({ next_run: '2026-12-24T18:00:00' })).toBe('Dec 24')
        expect(time({ is_active: false })).toBe('–')
    })

    it('says how often without the hour', () => {
        const often = (c: string) => howOften(task({ schedule: { CronTask: c } }))
        expect(often('0 9 * * *')).toBe('Every day')
        expect(often('0 9 * * 1-5')).toBe('Every weekday')
        expect(often('0 9 * * 5')).toBe('Every Friday')
        expect(often('0 9 1 * *')).toBe('Every month')
        expect(often('0 */6 * * *')).toBe('Every 6 hours')
        expect(often('5 4-9/2 * 3 *')).toBe('Custom schedule')
        expect(howOften(task({ schedule: { OneTimeTask: '2026-10-30T18:00:00' } }))).toBe('Once')
    })

    it('knows the tasks a calendar names once', () => {
        const daily = (c: string, is_active = true) => dailyTask(task({ schedule: { CronTask: c }, is_active }))
        expect(daily('0 */6 * * *')).toBe('day')
        expect(daily('0 9 * * MON-FRI')).toBe('weekday')
        expect(daily('0 9 * * 1')).toBeNull()
        expect(daily('0 9 * * *', false)).toBeNull()
    })

    it('says what went wrong with the last run', () => {
        expect(trouble(task({ last_run: run({ state: 'interrupted' }) }))).toBe('Last run was cut off')
        expect(trouble(task({ last_run: run() }))).toBeNull()
        expect(trouble(task())).toBeNull()
    })
})

describe('dayChips', () => {
    const now = new Date(2026, 9, 30, 12, 4)
    const day = new Date(2026, 9, 31)

    it('draws a task that runs once as a single chip, and one that runs often as one repeat chip', () => {
        const chips = dayChips([task({ slug: 'once' }), task({ slug: 'often', title: 'Often', schedule: { CronTask: '0 */6 * * *' } })], day, now)
        expect(chips.map((c) => c.kind)).toEqual(['repeat', 'single'])
        const repeat = chips[0]
        expect(repeat.kind === 'repeat' && repeat.count).toBe(4)
    })

    it('leaves out a past moment nobody recorded', () => {
        expect(dayChips([task()], wall('2026-10-28T12:00:00'), now)).toEqual([])
    })

    it('keeps the run on record in the past', () => {
        const t = task({ last_run: run({ ran_at: '2026-10-28T12:00:00' }) })
        const [chip] = dayChips([t], wall('2026-10-28T12:00:00'), now)
        expect(chip.kind === 'single' && chip.state).toBe('answered')
    })

    it('puts repeats first, then the day in time order', () => {
        const a = task({ slug: 'a', title: 'A', schedule: { CronTask: '30 10 * * *' } })
        const b = task({ slug: 'b', title: 'B', schedule: { CronTask: '0 10 * * *' } })
        const chips = dayChips([a, b], day, now)
        expect(chips.map((c) => c.task.slug)).toEqual(['b', 'a'])
    })
})

describe('dayView', () => {
    const now = new Date(2026, 9, 30, 12, 4)
    const day = new Date(2026, 9, 31)

    it('keeps a task that runs a few times as blocks and in the repeat card', () => {
        const v = dayView([task({ schedule: { CronTask: '0 */6 * * *' } })], day, now)
        expect(v.blocks).toHaveLength(4)
        expect(v.repeats).toHaveLength(1)
        expect(v.repeats[0].dense).toBe(false)
    })

    it('keeps a busy task out of the timeline', () => {
        const v = dayView([task({ schedule: { CronTask: '*/30 * * * *' } })], day, now)
        expect(v.blocks).toHaveLength(0)
        expect(v.repeats[0].dense).toBe(true)
        expect(v.repeats[0].moments).toHaveLength(48)
    })

    it('orders the card by the soonest next run', () => {
        const slow = task({ slug: 'slow', title: 'Slow', schedule: { CronTask: '0 0,12 * * *' } })
        const quick = task({ slug: 'quick', title: 'Quick', schedule: { CronTask: '0 */4 * * *' } })
        const v = dayView([slow, quick], day, now)
        expect(v.repeats.map((r) => r.task.slug)).toContain('quick')
        expect(v.repeats).toHaveLength(2)
    })
})
