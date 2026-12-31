import { describe, expect, it } from 'vitest'
import { draftFacts, savedFacts } from './agentFacts'
import { newDraft, toggleSelfManage, type AgentDraft } from './agentDraft'

const withForm = (patch: Partial<AgentDraft['form']>, draft = newDraft('custom')): AgentDraft => ({ ...draft, form: { ...draft.form, ...patch } })

describe('what a portrait says an agent can do', () => {
    it('gives every new agent memory, skills, a schedule, the starting addons and what it learns by default', () => {
        expect(draftFacts(newDraft('custom'))).toEqual({
            capabilities: ['memory', 'skills', 'schedule', 'web', 'docs', 'learns'],
            managesAgents: false,
        })
    })

    it('adds each switched-on ability in the order a portrait lists them, and the crown for Metavizier', () => {
        const draft = withForm({ tts: true, stt: true, imageGen: true, dreamEnabled: true, readImage: true })
        const facts = draftFacts({
            ...draft,
            addons: [...draft.addons, { kind: 'shell', name: 'Shell', settings: {} }, { kind: 'metavizier', name: 'Metavizier', settings: {} }],
            selfManage: toggleSelfManage(true),
        })
        expect(facts).toEqual({
            capabilities: ['memory', 'skills', 'schedule', 'web', 'docs', 'voice', 'draws', 'learns', 'dreams', 'reads', 'commands', 'self'],
            managesAgents: true,
        })
    })

    it('lists a saved agent’s addons the Config draft does not hold, and what its grants allow', () => {
        const detail = { tts: false, stt: true, image_gen: true, reflection_enabled: false, dream_enabled: true, read_image: true }
        const facts = savedFacts(detail, [{ kind: 'office' }, { kind: 'metavizier' }], { addon: true, channel: false, mcp: false })
        expect(facts).toEqual({
            capabilities: ['memory', 'skills', 'schedule', 'docs', 'voice', 'draws', 'dreams', 'reads', 'self'],
            managesAgents: true,
        })
    })
})
