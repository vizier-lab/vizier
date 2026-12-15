import { describe, expect, it } from 'vitest'
import { agentNames, deleteServerQuestion, filterCount, findAddons, onlyGlobalQuestion, turnOffQuestion, usageText } from './installIntegrations'

const agents = (...names: string[]) => names.map((name) => ({ name }))

describe('who uses an integration', () => {
    it('counts them, and says so when it is stopped', () => {
        expect(usageText({ agents: [], on: true })).toBe('Not in use')
        expect(usageText({ agents: agents('Atlas'), on: true })).toBe('1 agent')
        expect(usageText({ agents: agents('Atlas', 'Nova'), on: false })).toBe('Stopped on 2 agents')
    })

    it('names three at most', () => {
        expect(agentNames(agents('A'))).toBe('A')
        expect(agentNames(agents('A', 'B'))).toBe('A and B')
        expect(agentNames(agents('A', 'B', 'C'))).toBe('A, B and C')
        expect(agentNames(agents('A', 'B', 'C', 'D', 'E'))).toBe('A, B and 3 others')
    })
})

describe('the question before turning something off', () => {
    it('is not asked when nobody is affected', () => {
        expect(turnOffQuestion({ name: 'Shell', family: 'addon', agents: [] })).toBeNull()
        expect(onlyGlobalQuestion({ agents: [] })).toBeNull()
    })

    it('says what stops, when, and that the setup is kept', () => {
        expect(turnOffQuestion({ name: 'Shell', family: 'addon', agents: agents('Atlas') })?.message).toBe(
            'Atlas loses the Shell tools from the next turn. Its setup is kept and comes back when you turn it on again.'
        )
        expect(turnOffQuestion({ name: 'Telegram', family: 'channel', agents: agents('Atlas', 'Nova') })?.message).toBe(
            'The Telegram bots of Atlas and Nova disconnect right away. Their setup is kept and comes back when you turn it on again.'
        )
        expect(onlyGlobalQuestion({ agents: agents('Atlas', 'Ops') })?.message).toContain('The servers Atlas and Ops have of their own stop from the next turn.')
    })
})

describe('the question before deleting a global server', () => {
    it('is always asked, and names who loses it', () => {
        expect(deleteServerQuestion({ name: 'github', agents: [] }).message).toBe('No agent is connected to it. This can’t be undone.')
        expect(deleteServerQuestion({ name: 'github', agents: agents('Atlas', 'Nova') }).message).toBe(
            'Atlas and Nova lose the github tools from the next turn. This can’t be undone.'
        )
    })
})

describe('finding an addon among many', () => {
    // As many as an install could have: 50 addons, every fifth one off, some used by 100 agents.
    const crowd = agents(...Array.from({ length: 100 }, (_, i) => `Agent ${i}`))
    const kinds = Array.from({ length: 50 }, (_, i) => ({
        id: `k${i}`,
        name: `Addon ${i}`,
        description: i === 7 ? 'Fetch webpages' : 'Something else',
        on: i % 5 !== 0,
        agents: i < 12 ? crowd : [],
    }))

    it('counts each filter over all of them', () => {
        expect([filterCount(kinds, 'all'), filterCount(kinds, 'used'), filterCount(kinds, 'off')]).toEqual([50, 12, 10])
    })

    it('searches names and descriptions, within the filter', () => {
        expect(findAddons(kinds, 'all', '  WEBPAGES ')).toEqual(['k7'])
        expect(findAddons(kinds, 'all', 'addon 49')).toEqual(['k49'])
        expect(findAddons(kinds, 'off', 'webpages')).toEqual([])
        expect(findAddons(kinds, 'off', '')).toHaveLength(10)
    })
})
