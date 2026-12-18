import { expect, it } from 'vitest'
import type { DreamItem, LearningChange, LearningItem, ReflectionItem } from '../api/endpoints/learning'
import { byDay, changeHref, changeName, dayTitle, daySummary, dreamHeadline, leadLine, merge, nextMoment, pastMoment, journalLink } from './learning'

const now = new Date(2026, 11, 18, 14)
const at = (day: number, hour: number) => new Date(2026, 11, day, hour).toISOString()

const reflection = (id: string, over: Partial<ReflectionItem> = {}): ReflectionItem => ({
    type: 'reflection',
    id,
    at: at(18, 11),
    chat: { title: 'Release prep', channel: 'http', href: '/a/chat/1' },
    learned: ['Tagged from develop.'],
    noticed: [],
    changes: [],
    reviewed: null,
    cost_usd: null,
    ...over,
})

const change = (over: Partial<LearningChange> = {}): LearningChange => ({
    kind: 'memory',
    action: 'updated',
    bundle: 'default',
    name: 'releasing',
    seq: 1,
    exists: true,
    ...over,
})

const dream = (over: Partial<DreamItem> = {}): DreamItem => ({
    type: 'dream',
    cycle_id: 'd',
    started_at: at(18, 3),
    ended_at: at(18, 3),
    state: 'complete',
    reviewed_entries: 4,
    sessions_read: 0,
    duration_ms: 120_000,
    report: 'Tidied.',
    changes: [],
    more: 0,
    model: null,
    cost_usd: null,
    ...over,
})

it('names a day and a moment by how far off it is', () => {
    expect(dayTitle(at(18, 1), now)).toBe('Today')
    expect(dayTitle(at(17, 23), now)).toBe('Yesterday')
    expect(dayTitle(at(14, 3), now)).toBe('Mon 14 Dec')
    expect(pastMoment(at(18, 3), now)).toBe('today at 03:00')
    expect(pastMoment(at(14, 3), now)).toBe('on Dec 14 at 03:00')
    expect(nextMoment(at(18, 15), now)).toBe('today at 15:00')
    expect(nextMoment(at(19, 3), now)).toBe('tonight at 03:00')
    expect(nextMoment(at(19, 9), now)).toBe('tomorrow at 09:00')
    expect(nextMoment(at(24, 3), now)).toBe('on Dec 24 at 03:00')
})

it('puts items under their days and says what each day holds', () => {
    const items: LearningItem[] = [
        reflection('a'),
        reflection('b', { chat: null }),
        reflection('c', { chat: null }),
        reflection('n', { chat: null, learned: [], noticed: ['Again.'] }),
        dream({ started_at: at(17, 3) }),
    ]
    const days = byDay(items, now)
    expect(days.map((d) => [d.title, d.summary, d.items.length])).toEqual([
        ['Today', 'Learned from 2 chats', 4],
        ['Yesterday', 'Only a dream', 1],
    ])
    expect(daySummary([reflection('n', { learned: [], noticed: ['x'] })])).toBe('')
})

it('keeps older items when the newest page is read again', () => {
    const old = reflection('old', { at: at(10, 9) })
    const running = dream({ state: 'running', started_at: at(18, 12) })
    const merged = merge([reflection('a'), old], [running, reflection('a', { learned: ['Changed.'] })])
    expect(merged.map((i) => (i.type === 'dream' ? i.cycle_id : i.id))).toEqual(['d', 'a', 'old'])
    expect((merged[1] as ReflectionItem).learned).toEqual(['Changed.'])
})

it('says in one line what a dream did', () => {
    const two = [change(), change({ name: 'ci' }), change({ kind: 'function', bundle: '', name: 'f' })]
    expect(dreamHeadline(dream({ changes: two }))).toBe('Reviewed 4 entries and tidied 2 memories')
    expect(dreamHeadline(dream({ reviewed_entries: 1 }))).toBe('Reviewed 1 entry')
    expect(dreamHeadline(dream({ changes: [two[2]] }))).toBe('Reviewed 4 entries and made 1 change')
    expect(dreamHeadline(dream({ reviewed_entries: 0, sessions_read: 5, changes: two }))).toBe('Reread 5 chats and changed 2 memories')
    expect(dreamHeadline(dream({ state: 'running' }), 3)).toBe('Reviewing 3 entries')
    expect(dreamHeadline(dream({ state: 'failed' }))).toBe('Stopped before it finished')
})

it('says what waits for the next dream', () => {
    expect(leadLine({ unreviewed: 2, nextDream: at(19, 3), now })).toBe('2 entries are waiting to be reviewed. The next dream runs tonight at 03:00.')
    expect(leadLine({ unreviewed: 1, now })).toBe('1 entry is waiting to be reviewed. Dreaming is off.')
    expect(leadLine({ unreviewed: 0, nextDream: at(19, 3), now })).toBe('Everything here has been reviewed. The next dream runs tonight at 03:00.')
})

it('names a change and opens it while it is there', () => {
    expect(changeName(change())).toBe('releasing')
    expect(changeName(change({ bundle: 'vizier' }))).toBe('vizier/releasing')
    expect(changeHref('a', change({ bundle: 'vizier' }))).toBe('/a/memory/vizier/releasing')
    expect(changeHref('a', change({ kind: 'task', name: 'standup' }))).toBe('/a/tasks/standup')
    expect(changeHref('a', change({ exists: false }))).toBeUndefined()
})

it('links a saved version to what explains it', () => {
    expect(journalLink('talos', { entry: 'e1' })).toEqual({ label: 'See what it learned', href: '/talos/learning?entry=e1' })
    expect(journalLink('talos', { cycle: 'c1' })).toEqual({ label: 'See the dream', href: '/talos/learning?cycle=c1' })
    expect(journalLink('talos', {})).toBeUndefined()
})
