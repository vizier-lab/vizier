import { beforeEach, describe, expect, it, vi } from 'vitest'
import type { ImportPlan } from '../api/endpoints/agentFile'
import type { UploadInit } from '../api/transport/common'
import { ApiError } from '../api/client'

const inspectImport = vi.fn()
vi.mock('../api/endpoints/agentFile', () => ({ inspectImport: (f: File, init?: UploadInit) => inspectImport(f, init) }))

import { choicesOf, draftOf, heldParts, leftOutItems, modelNotes, nothingToSetUp, requirementOf, setUpOf, startingDecisions, stepOf, stillMissing, unreadableReason, useImport } from './importDraft'

const plan: ImportPlan = {
    file: { form: 'archive', bytes: 4800, vizier_version: '0.18.0' },
    agent: {
        agent_id: 'pele-2',
        name: 'Pele',
        provider: 'dummyplug',
        model: 'dummyplug',
        system_prompt: 'You are Pele.',
        tools: { fetch: true, timeout: '30m' },
        // A setting the page doesn't show travels unchanged.
        ...({ chunking: { max_tokens: 400 } } as object),
    },
    parts: {
        memories: { count: 2, bytes: 900 },
        journal: { count: 0, bytes: 0 },
        artifacts: { count: 1, bytes: 11 },
    },
    model: { state: 'met' },
    integrations: [],
    secrets: [],
    schedules: [
        {
            slug: 'weekly-digest',
            title: 'Weekly digest',
            instruction: 'Sum up',
            schedule: { cron: '0 9 * * 1' },
            active: true,
        },
    ],
    triggers: [
        {
            slug: 'new-booking',
            kind: 'webhook',
            title: 'New booking',
            instruction: 'File it',
            active: false,
        },
    ],
    left_out: [],
    notes: [],
}

describe('importDraft', () => {
    it('fills Custom from the file, with no starting addons and the ID fixed', () => {
        const draft = draftOf(plan)
        expect(draft.form.agentId).toBe('pele-2')
        expect(draft.form.name).toBe('Pele')
        expect(draft.form.systemPrompt).toBe('You are Pele.')
        expect(draft.addons).toEqual([])
        expect(draft.idEdited).toBe(true)
    })

    it('starts with every part the file holds, and none it lacks', () => {
        expect(heldParts(plan)).toEqual(['memories', 'artifacts'])
    })

    it('sends the page over the file, and each schedule and trigger as it was', () => {
        const draft = draftOf(plan)
        draft.form.name = 'Pele II'
        const choices = choicesOf(plan, draft, { ...startingDecisions(plan), parts: ['memories'] })
        expect(choices.agent.name).toBe('Pele II')
        expect(
            (choices.agent as unknown as { chunking: unknown }).chunking
        ).toEqual({ max_tokens: 400 })
        expect(choices.parts).toEqual(['memories'])
        expect(choices.schedules).toEqual({ 'weekly-digest': true })
        expect(choices.triggers).toEqual({ 'new-booking': false })
    })

    it('handles planned collections and notes the ones that cannot be used', () => {
        const withCollections: ImportPlan = {
            ...plan,
            collections: [
                { requirement: { ref: 'collection.1', name: 'Team', models: [] }, state: { state: 'will_create' }, unavailable: [] },
                { requirement: { ref: 'collection.2', name: 'Gone', models: [] }, state: { state: 'unavailable', reason: 'role_models' }, unavailable: [] },
            ],
        }
        const draft = draftOf(withCollections)
        const setUp = setUpOf(withCollections, draft, startingDecisions(withCollections))
        expect(setUp.problems['collections.Gone']).toContain('does not allow it')
        expect(modelNotes(withCollections, draft.form).join('\n')).toContain('Team')
        expect(modelNotes(withCollections, draft.form).join('\n')).toContain('Gone')
        expect(stepOf(withCollections, 'collections.Gone')).toBe('setup')
        expect(requirementOf(withCollections, 'collections.Gone')).toBe('Gone')
        expect(nothingToSetUp(setUp)).toBe(false)
    })

    it('says why a file wasn’t opened', () => {
        expect(
            unreadableReason(
                new ApiError(422, 'file_unreadable', 'x', { reason: 'damaged' })
            )
        ).toMatch(/damaged/)
        expect(
            unreadableReason(new ApiError(403, 'forbidden', 'Not allowed'))
        ).toBe('Not allowed')
    })

    it('notes each model whose provider isn’t connected, until another is chosen', () => {
        const odd: ImportPlan = {
            ...plan,
            agent: { ...plan.agent, activities: { learning: { provider: 'acme', model: 'small' } } },
            notes: [
                { kind: 'newer_vizier', version: '9.0.0', unknown_keys: [] },
                { kind: 'activity_not_connected', activity: 'learning', provider: 'acme', model: 'small' },
            ],
        }
        const { form } = draftOf(odd)
        expect(modelNotes(odd, form)).toEqual(['Learning uses small, but acme isn’t connected here. Until it is, that work fails.'])
        expect(modelNotes(odd, form, ['acme'])).toEqual([])
        form.activities.learning = { ...form.activities.learning, provider: 'dummyplug', model: 'dummyplug' }
        expect(modelNotes(odd, form)).toEqual([])
        expect(modelNotes(plan, draftOf(plan).form)).toEqual([])
    })

    it('says what is left out and why', () => {
        const items = leftOutItems({ ...plan, left_out: [{ what: 'shell', name: 'shell', reason: 'role_shell' }, { what: 'function', name: 'weather', reason: 'role_functions' }, { what: 'integration', name: 'shell', reason: 'role_integrations' }] })
        expect(items).toEqual([
            { name: 'Run commands', reason: 'your role can’t let an agent run commands' },
            { name: 'weather (function)', reason: 'your role can’t add functions' },
            { name: 'shell (connection)', reason: 'your role can’t add connections' },
        ])
    })
})

const needy: ImportPlan = {
    ...plan,
    model: { state: 'provider_not_connected' },
    integrations: [
        { name: 'Brave', kind: 'brave_search', family: 'addon', needed: true, enabled: true, settings: {}, needs: ['api_key'], used_by: [], state: 'needs_key', missing: ['api_key'] },
        { name: 'docs', kind: 'mcp', family: 'mcp', needed: true, enabled: true, settings: {}, needs: ['command'], used_by: [], state: 'needs_key', missing: ['command'] },
        { name: 'linear', kind: 'mcp', family: 'mcp', needed: true, enabled: true, settings: { transport: 'http', uri: 'https://x' }, needs: [], used_by: [], state: 'met' },
    ],
    secrets: [
        { name: 'WEATHER', needed: true, used_by: ['weather'], state: 'needs_value' },
        { name: 'HOOK', needed: true, used_by: ['new-booking'], state: 'needs_value' },
    ],
}

describe('what an import still needs', () => {
    const all = ['provider', 'requirements.Brave.api_key', 'requirements.docs.command', 'requirements.WEATHER', 'requirements.HOOK']

    it('lists the model, connections and secrets that lack something, and counts the rest as ready', () => {
        const setUp = setUpOf(needy, draftOf(needy), startingDecisions(needy))
        expect(Object.keys(setUp.problems)).toEqual(all)
        expect(setUp.ready.map((r) => r.name)).toEqual(['linear'])
        expect(nothingToSetUp(setUp)).toBe(false)
        expect(nothingToSetUp(setUpOf(plan, draftOf(plan), startingDecisions(plan)))).toBe(true)
    })

    it('asks nothing for what is left behind, nor for a secret only that would read', () => {
        const decisions = { ...startingDecisions(needy), integrations: ['linear'], triggers: [] }
        expect(Object.keys(setUpOf(needy, draftOf(needy), decisions).problems)).toEqual(['provider', 'requirements.WEATHER'])
        const choices = choicesOf(needy, draftOf(needy), { ...decisions, entered: { Brave: { keys: { api_key: 'k' } } } })
        expect(choices.integrations).toEqual({ Brave: { action: 'removed' }, docs: { action: 'removed' }, linear: { action: 'keep' } })
        expect(choices.triggers).toEqual({})
        expect(choices.secrets).toEqual({ HOOK: { action: 'removed' } })
    })

    it('asks for the secret a connection names, unless the connection is left behind', () => {
        const named: ImportPlan = { ...needy, secrets: [{ name: 'LINEAR_TOKEN', needed: true, used_by: ['linear'], state: 'needs_value' }] }
        const start = startingDecisions(named)
        expect(setUpOf(named, draftOf(named), start).secrets.map((r) => r.name)).toEqual(['LINEAR_TOKEN'])
        const without = { ...start, integrations: ['Brave', 'docs'] }
        expect(setUpOf(named, draftOf(named), without).secrets).toEqual([])
        expect(choicesOf(named, draftOf(named), without).secrets).toEqual({ LINEAR_TOKEN: { action: 'removed' } })
    })

    it('is satisfied by keys, by settings, by another model, and by a provider connected meanwhile', () => {
        const draft = draftOf(needy)
        const decisions = {
            ...startingDecisions(needy),
            entered: { Brave: { settings: { api_key: 'k' } }, docs: { settings: { transport: 'http', uri: 'https://docs' } } },
            secrets: { WEATHER: 'w', HOOK: 'h' },
        }
        expect(Object.keys(setUpOf(needy, draft, decisions).problems)).toEqual(['provider'])
        expect(setUpOf(needy, draft, decisions, true).problems).toEqual({})
        draft.form.provider = 'openai'
        expect(setUpOf(needy, draft, decisions).problems).toEqual({})
        const choices = choicesOf(needy, draft, decisions)
        expect(choices.integrations.docs).toEqual({ action: 'keep', settings: { transport: 'http', uri: 'https://docs' } })
        expect(choices.secrets).toEqual({ WEATHER: { action: 'set', value: 'w' }, HOOK: { action: 'set', value: 'h' } })
    })

    it('wants a remote server’s address in place of a command', () => {
        expect(stillMissing(needy.integrations[1], { settings: { transport: 'http', uri: ' ' } })).toEqual(['uri'])
        expect(stillMissing(needy.integrations[1], { settings: { transport: 'local', command: 'npx' } })).toEqual([])
    })

    it('finds the step and the row a refusal is about', () => {
        expect(stepOf(needy, 'requirements.Brave.api_key')).toBe('setup')
        expect(requirementOf(needy, 'requirements.Brave.api_key')).toBe('Brave')
        expect(requirementOf(needy, 'requirements.HOOK')).toBe('HOOK')
        expect(stepOf(needy, 'triggers.new-booking')).toBe('choose')
        expect(stepOf(needy, 'agent.agent_id')).toBe('review')
    })
})

describe('the file being imported', () => {
    const file = (name: string) => new File(['x'], name)
    const stage = () => useImport.getState().held.stage
    beforeEach(() => {
        inspectImport.mockReset()
        useImport.getState().drop()
    })

    it('is sent, checked, and then ready', async () => {
        let init!: UploadInit
        let answer!: (p: ImportPlan) => void
        inspectImport.mockImplementation((_f, i) => ((init = i), new Promise((r) => (answer = r))))
        const opened = useImport.getState().open(file('a.vz'))
        expect(useImport.getState().held).toMatchObject({ stage: 'sending' })
        init.onProgress!({ sent: 25, total: 100 })
        expect(useImport.getState().held).toMatchObject({ stage: 'sending', sent: 0.25 })
        init.onProgress!({ sent: 100, total: 100 })
        expect(stage()).toBe('checking')
        answer(plan)
        await opened
        expect(useImport.getState().held).toMatchObject({ stage: 'ready', plan })
    })

    it('says why it failed, and can be tried again', async () => {
        inspectImport.mockRejectedValueOnce(new ApiError(422, 'file_unreadable', 'x', { reason: 'damaged' }))
        const picked = file('a.vz')
        await useImport.getState().open(picked)
        expect(useImport.getState().held).toMatchObject({ stage: 'failed', file: picked, reason: expect.stringMatching(/damaged/) })
        inspectImport.mockResolvedValueOnce(plan)
        await useImport.getState().open(picked)
        expect(stage()).toBe('ready')
    })

    it('is replaced by a second one, whose answer is the only one heard', async () => {
        const answers: ((p: ImportPlan) => void)[] = []
        const signals: AbortSignal[] = []
        inspectImport.mockImplementation((_f, i) => (signals.push(i.signal), new Promise((r) => answers.push(r))))
        const first = useImport.getState().open(file('a.vz'))
        const second = useImport.getState().open(file('b.vz'))
        expect(signals[0].aborted).toBe(true)
        answers[0](plan)
        await first
        expect(useImport.getState().held).toMatchObject({ stage: 'sending', file: { name: 'b.vz' } })
        answers[1](plan)
        await second
        expect(useImport.getState().held).toMatchObject({ stage: 'ready', file: { name: 'b.vz' } })
    })

    it('is forgotten when the page is left', () => {
        inspectImport.mockImplementation(() => new Promise(() => {}))
        void useImport.getState().open(file('a.vz'))
        useImport.getState().drop()
        expect(stage()).toBe('none')
    })
})
