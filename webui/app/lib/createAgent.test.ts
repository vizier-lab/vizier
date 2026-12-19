import { beforeEach, describe, expect, it, vi } from 'vitest'

const calls: string[] = []
const createAgent = vi.fn(async (_input: unknown) => {
    calls.push('agent')
    return {}
})
const setGrant = vi.fn(async (_id: string, family: string) => {
    calls.push(`grant:${family}`)
    return {}
})
const createIntegration = vi.fn(async (_id: string, body: { kind: string }) => {
    calls.push(`addon:${body.kind}`)
    if (body.kind === 'brave_search') throw new Error('needs an API key')
    return {}
})

vi.mock('../api/endpoints/agents', () => ({ createAgent: (i: unknown) => createAgent(i), listAgents: async () => [], agentsHealth: async () => [] }))
const importAgent = vi.fn(async (_file: File, choices: { agent: { agent_id: string } }) => {
    calls.push(`import:${choices.agent.agent_id}`)
    if (choices.agent.agent_id === 'pele') throw new Error('An agent with the ID \'pele\' already exists')
    return {}
})
vi.mock('../api/endpoints/agentFile', () => ({ importAgent: (f: File, c: { agent: { agent_id: string } }) => importAgent(f, c) }))
vi.mock('../api/endpoints/integrations', () => ({
    setGrant: (id: string, f: string) => setGrant(id, f),
    createIntegration: (id: string, b: { kind: string }) => createIntegration(id, b),
}))

const { createFromDraft, importFromFile } = await import('./createAgent')
const { newDraft, toggleSelfManage } = await import('./agentDraft')
const { useAgents } = await import('../stores/agents')

const draft = () => {
    const d = newDraft('guided')
    return { ...d, form: { ...d.form, agentId: 'talos', name: 'Talos', provider: 'dummyplug', model: 'dummy' } }
}

beforeEach(() => {
    calls.length = 0
    createAgent.mockClear()
})

describe('createFromDraft', () => {
    it('creates the agent, then its grants, then each addon in order', async () => {
        const d = { ...draft(), selfManage: { ...toggleSelfManage(true), mcp: false } }
        const created = await createFromDraft(d)
        expect(calls).toEqual(['agent', 'grant:addon', 'grant:channel', 'addon:http', 'addon:office'])
        expect(created).toEqual({ agentId: 'talos', failures: [] })
        expect(useAgents.getState().creating).toEqual([])
    })

    it('keeps the agent when an addon is refused, and says which', async () => {
        const d = { ...draft(), addons: [...draft().addons, { kind: 'brave_search', name: 'Brave Search', settings: {} }] }
        const created = await createFromDraft(d)
        expect(created.failures).toEqual([{ step: 'Brave Search', message: 'needs an API key' }])
    })

    it('throws the server reason when the agent itself is refused, and sets up nothing else', async () => {
        createAgent.mockImplementationOnce(async () => {
            throw new Error('the model is not offered')
        })
        await expect(createFromDraft({ ...draft(), selfManage: toggleSelfManage(true) })).rejects.toThrow('the model is not offered')
        expect(calls).toEqual([])
        expect(useAgents.getState().creating).toEqual([])
    })
})

describe('importFromFile', () => {
    const choices = (agentId: string) => ({ agent: { agent_id: agentId, name: 'Pele', provider: 'dummyplug', model: 'dummy' }, parts: [], schedules: {}, triggers: {}, integrations: {}, secrets: {} })

    it('imports in one call, with the same pending tile as a create', async () => {
        const seen: boolean[] = []
        importAgent.mockImplementationOnce(async (_f, c) => {
            seen.push(useAgents.getState().creating.some((p) => p.agentId === c.agent.agent_id))
            return {}
        })
        const created = await importFromFile(new File(['x'], 'pele.vz'), choices('pele-2'))
        expect(created).toEqual({ agentId: 'pele-2', failures: [] })
        expect(seen).toEqual([true])
        expect(useAgents.getState().creating).toEqual([])
    })

    it('throws the server’s reason and leaves no pending tile', async () => {
        await expect(importFromFile(new File(['x'], 'pele.vz'), choices('pele'))).rejects.toThrow('already exists')
        expect(useAgents.getState().creating).toEqual([])
    })
})
