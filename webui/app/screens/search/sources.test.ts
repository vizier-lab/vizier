import { beforeEach, describe, expect, it, vi } from 'vitest'
import type { Agent } from '../../api/endpoints/agents'
import { commandList } from './commands'
import { agentHits } from './localSources'
import { ranges, suggest } from './match'
import { pageHits } from './pages'
import { clearRecent, lastUsed, recentPlaces, recordRecent } from './recent'

vi.mock('../../api/transport', () => ({ transport: { authMode: 'http' } }))

const agent = (agent_id: string, name: string, actions: string[] = ['chat'], description?: string): Agent =>
    ({ agent_id, name, description, access: { level: 'custom', actions } }) as Agent

const pele = agent('pele', 'Pele', ['chat', 'read_memory', 'manage_tasks', 'integrations'], 'books and invoices')
const linus = agent('linus', 'Linus')

beforeEach(() => {
    const held = new Map<string, string>()
    vi.stubGlobal('localStorage', {
        getItem: (k: string) => held.get(k) ?? null,
        setItem: (k: string, v: string) => held.set(k, v),
        removeItem: (k: string) => held.delete(k),
    })
})

describe('recent places', () => {
    it('keeps ten per person, newest first, one per address', () => {
        for (let i = 0; i < 12; i += 1) recordRecent('ana', { href: `/pele/chat/${i}`, title: `Chat ${i}`, kind: 'chat', agentId: 'pele' }, i)
        recordRecent('ana', { href: '/pele/chat/5', title: 'Chat 5 again', kind: 'chat', agentId: 'pele' }, 99)
        const places = recentPlaces('ana')
        expect(places).toHaveLength(10)
        expect(places[0].title).toBe('Chat 5 again')
        expect(places.filter((p) => p.href === '/pele/chat/5')).toHaveLength(1)
        expect(lastUsed(places, 'pele')).toBe(99)
        expect(recentPlaces('ben')).toEqual([])
        clearRecent('ana')
        expect(recentPlaces('ana')).toEqual([])
    })
})

describe('agents', () => {
    const options = { health: {}, recent: [], current: 'pele' }

    it('matches on name, id and description, in name order', () => {
        expect(agentHits([pele, linus], { ...options, words: [] }).map((h) => h.agent.name)).toEqual(['Linus', 'Pele'])
        expect(agentHits([pele, linus], { ...options, words: ['invoic'] }).map((h) => h.agent.name)).toEqual(['Pele'])
    })

    it('says which one you are in', () => {
        expect(agentHits([pele], { ...options, words: [] })[0].fact).toBe('here')
    })
})

describe('pages', () => {
    const who = { can: () => false, desktop: false }

    it('finds a page by a keyword, its own title first', () => {
        const hits = pageHits(['api'], who, [agent('pele', 'Pele', ['chat', 'secrets'])])
        expect(hits.map((h) => `${h.place}: ${h.title}`)).toEqual(['Settings: API keys', 'Pele: Secrets'])
    })

    it('leaves out what the role and the access do not cover', () => {
        expect(pageHits(['users'], who, [])).toEqual([])
        expect(pageHits(['users'], { can: (p) => p === 'users:manage', desktop: false }, [])).toHaveLength(1)
        expect(pageHits(['memory'], who, [linus])).toEqual([])
        expect(pageHits(['mcp'], who, [pele]).map((h) => h.href)).toEqual(['/pele/connections/mcp'])
    })
})

describe('commands', () => {
    const base = { words: [] as string[], agents: [pele, linus], can: () => true, canSwitchTheme: true }

    it('offers the current agent its own, and only with an agent', () => {
        expect(commandList({ ...base, current: pele }).map((c) => c.id)).toEqual(['new-chat', 'new-chat-with', 'new-schedule', 'create-agent', 'import-agent', 'create-api-key', 'switch-theme'])
        expect(commandList(base).map((c) => c.id)).not.toContain('new-chat')
    })

    it('leaves out what the role does not allow', () => {
        expect(commandList({ ...base, current: linus, can: () => false, canSwitchTheme: false }).map((c) => c.id)).toEqual(['new-chat', 'new-chat-with'])
    })
})

describe('bold ranges', () => {
    it('counts characters and joins ranges that touch', () => {
        expect(ranges('👋 invoice', ['invo', 'voice'])).toEqual([[2, 9]])
        expect(ranges('nothing', ['x'])).toEqual([])
    })
})

describe('a spelling to try', () => {
    it('is a known word one letter away', () => {
        expect(suggest('hartman', ['Hartmann GmbH'])).toBe('Hartmann')
        expect(suggest('lnius', ['Linus'])).toBe('Linus')
        expect(suggest('pele', ['Pele'])).toBeUndefined()
        expect(suggest('zebra', ['Linus'])).toBeUndefined()
    })
})
