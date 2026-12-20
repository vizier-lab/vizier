import { describe, expect, it } from 'vitest'
import type { SearchGroup, SearchKind, SearchResult } from '../../api/endpoints/search'
import { latest } from './latest'
import { chipCounts, emptyGroups, nextChip, typedGroups, type Answers } from './results'

const result = (kind: SearchKind, id: string): SearchResult => ({
    kind,
    id,
    title: id,
    agent: { id: 'pele', name: 'Pele' },
    target: { route: 'chat', params: { agent: 'pele' } },
})

const group = (kind: SearchKind, ids: string[], total = ids.length, next?: string): SearchGroup => ({ kind, total, results: ids.map((i) => result(kind, i)), next })

const answers: Answers = {
    chats: group('chats', ['title']),
    messages: group('messages', ['m1', 'm2', 'm3'], 12),
    memory: group('memory', ['doc']),
}

const page = { href: '/settings/api-keys', title: 'API keys', place: 'Settings', icon: 'key' as const, keywords: '' }

const shown = (groups: ReturnType<typeof typedGroups>) =>
    groups.map((g) => [g.label, g.count, g.rows.map((r) => (r.type === 'result' ? r.result.id : r.type === 'more' ? `all ${r.total}` : r.type))])

describe('the typed list', () => {
    it('groups by kind, chat titles above messages, cut to three with the true count', () => {
        expect(shown(typedGroups({ filter: 'all', answers, agents: [], pages: [page] }))).toEqual([
            ['Chats', 13, ['title', 'm1', 'm2', 'all 13']],
            ['Memory', 1, ['doc']],
            ['Pages', 1, ['page']],
        ])
    })

    it('shows one kind in full under its filter', () => {
        expect(shown(typedGroups({ filter: 'chats', answers, agents: [], pages: [page] }))).toEqual([['Chats', 13, ['title', 'm1', 'm2', 'm3']]])
    })

    it('holds messages back until every chat title has been paged in', () => {
        const paging: Answers = { chats: group('chats', ['a'], 30, 'more'), messages: group('messages', ['m1']) }
        expect(shown(typedGroups({ filter: 'chats', answers: paging, agents: [], pages: [] }))).toEqual([['Chats', 31, ['a']]])
    })

    it('counts the chips and lets Tab skip the empty ones', () => {
        const counts = chipCounts(answers, [])
        expect(counts).toEqual({ chats: 13, memory: 1, artifacts: 0, pages: 0 })
        expect(nextChip('memory', 1, counts)).toBe('all')
        expect(nextChip('all', -1, counts)).toBe('memory')
        expect(chipCounts(undefined, [page]).chats).toBeUndefined()
    })

    it('leaves out an empty section when nothing is typed', () => {
        expect(emptyGroups([], [])).toEqual([])
    })
})

describe('requests', () => {
    it('drops the answer a newer request has overtaken', async () => {
        const requests = latest()
        let finish: (v: string) => void = () => {}
        const first = requests.run(() => new Promise<string>((resolve) => (finish = resolve)))
        const second = requests.run(async () => 'new')
        finish('old')
        expect(await first).toBeUndefined()
        expect(await second).toBe('new')
    })

    it('passes a failure on only while it is the newest', async () => {
        const requests = latest()
        await expect(requests.run(() => Promise.reject(new Error('down')))).rejects.toThrow('down')
        const stale = requests.run((signal) => new Promise((_, reject) => signal.addEventListener('abort', () => reject(new Error('aborted')))))
        requests.cancel()
        expect(await stale).toBeUndefined()
    })
})
