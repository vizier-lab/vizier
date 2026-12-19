import { describe, expect, it } from 'vitest'
import type { ImportPlan } from '../api/endpoints/agentFile'
import { ApiError } from '../api/client'
import {
    choicesOf,
    draftOf,
    dropImport,
    heldImport,
    heldParts,
    holdImport,
    unreadableReason,
} from './importDraft'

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
    it('holds the picked file until the page lets go of it', () => {
        const file = new File(['x'], 'pele.vz')
        holdImport({ file, plan })
        expect(heldImport()?.file).toBe(file)
        expect(heldImport()?.file).toBe(file)
        dropImport()
        expect(heldImport()).toBeUndefined()
    })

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
        const choices = choicesOf(plan, draft, ['memories'])
        expect(choices.agent.name).toBe('Pele II')
        expect(
            (choices.agent as unknown as { chunking: unknown }).chunking
        ).toEqual({ max_tokens: 400 })
        expect(choices.parts).toEqual(['memories'])
        expect(choices.schedules).toEqual({ 'weekly-digest': true })
        expect(choices.triggers).toEqual({ 'new-booking': false })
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
})
