import { describe, expect, it } from 'vitest'
import { draftProblems, grantedFamilies, hasAnswers, missingAddonFields, newDraft, selfManageOn, setSelfManage, toggleSelfManage, withoutTurnedOff } from './agentDraft'

describe('a new draft', () => {
    it('starts with reading the web and documents, and no self-management', () => {
        const d = newDraft('custom')
        expect(d.addons.map((a) => a.kind)).toEqual(['http', 'office'])
        expect(selfManageOn(d.selfManage)).toBe(false)
        expect(hasAnswers(d)).toBe(false)
    })

    it('leaves out an addon that is off for every agent, which is nothing to lose', () => {
        const kinds = [{ id: 'http', turned_off: true }, { id: 'office' }]
        const d = withoutTurnedOff(newDraft('custom'), kinds)
        expect(d.addons.map((a) => a.kind)).toEqual(['office'])
        expect(hasAnswers(d, kinds)).toBe(false)
        expect(hasAnswers({ ...d, addons: [] }, kinds)).toBe(true)
        expect(withoutTurnedOff(d, kinds)).toBe(d)
    })

    it('counts a name, a picture or another addon as something to lose', () => {
        const d = newDraft('guided')
        expect(hasAnswers({ ...d, form: { ...d.form, name: 'Talos' } })).toBe(true)
        expect(hasAnswers({ ...d, form: { ...d.form, avatarUrl: 'file://x' } })).toBe(true)
        expect(hasAnswers({ ...d, addons: [...d.addons, { kind: 'brave_search', name: 'Brave', settings: {} }] })).toBe(true)
        expect(hasAnswers({ ...d, addons: [] })).toBe(true)
    })
})

describe('self-management', () => {
    it('allows all three when turned on, and goes off with the last one', () => {
        let sm = toggleSelfManage(true)
        expect(grantedFamilies(sm)).toEqual(['addon', 'channel', 'mcp'])
        sm = setSelfManage(setSelfManage(sm, 'mcp', false), 'channel', false)
        expect(selfManageOn(sm)).toBe(true)
        sm = setSelfManage(sm, 'addon', false)
        expect(selfManageOn(sm)).toBe(false)
    })
})

describe('draftProblems', () => {
    const kinds = [{ id: 'brave_search', name: 'Brave Search', fields: [{ key: 'api_key', label: 'API key', type: 'secret', required: true }] }]

    it('asks Guided what the agent helps with, but not Custom', () => {
        const g = newDraft('guided')
        expect(Object.keys(draftProblems(g, 'who')).sort()).toEqual(['agentId', 'name', 'systemPrompt'])
        expect(Object.keys(draftProblems(newDraft('custom'), 'who')).sort()).toEqual(['agentId', 'name'])
    })

    it('names an addon setting that is still empty', () => {
        const d = { ...newDraft('custom'), addons: [{ kind: 'brave_search', name: 'Brave Search', settings: {} }] }
        expect(draftProblems(d, 'abilities', kinds)).toEqual({ 'addon:brave_search': 'Brave Search needs API key.' })
        expect(missingAddonFields(kinds[0], { api_key: 'k' })).toEqual([])
    })
})
