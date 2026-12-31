import { describe, expect, it } from 'vitest'
import type { HookView, ProgramCheck } from '../api/endpoints/plugins'
import { asksFor, blockerText, bringsWith, consequenceQuestion, healthFact, programFact, stepOf } from './plugins'

const hook = (h: Partial<HookView>): HookView => ({ id: 'h', at: 'message', guard: false, after: false, denies_on_failure: false, ...h })
const program = (p: Partial<ProgramCheck>): ProgramCheck => ({ name: 'Git LFS', command: 'git-lfs', state: 'unchecked', optional: false, build: true, run: true, ...p })

describe('what a plugin asks for', () => {
    it('says first what it can read, and of which tools', () => {
        const facts = asksFor({ adds: [{ kind: 'network', name: 'a.example' }], hooks: [hook({ at: 'reply' }), hook({ at: 'before_tool', tools: ['shell_exec'], guard: true, denies_on_failure: true })] })
        expect(facts.map((f) => f.name)).toEqual(['Read tool calls and replies', 'Change or block them', 'Use the network'])
        expect(facts[0].detail).toContain('shell_exec')
        expect(facts[1].detail).toContain('blocked')
    })
    it('doesn’t say that what only runs afterwards changes anything', () => {
        expect(asksFor({ adds: [], hooks: [hook({ after: true })] }).map((f) => f.name)).toEqual(['Read messages'])
    })
    it('says that a model costs money', () => {
        expect(asksFor({ adds: [{ kind: 'model', name: 'To sort them' }], hooks: [] })).toEqual([{ icon: 'brain', name: 'Ask a model, which costs money', detail: 'To sort them' }])
    })
})

it('names the tools it brings, or that they aren’t known yet', () => {
    expect(bringsWith([{ kind: 'tool', name: 'a' }, { kind: 'tool', name: 'b' }])[0]).toMatchObject({ name: '2 tools', detail: 'a and b' })
    expect(bringsWith([])[0].detail).toContain('once it runs')
    expect(bringsWith([{ kind: 'guard', name: 'g' }])).toHaveLength(1)
})

it('shows how to install only what is missing', () => {
    expect(programFact(program({ wanted: '>=3', install: 'brew install git-lfs' }))).toMatchObject({ state: 'met', fact: 'Found', command: undefined, detail: 'To build and run. The version is checked once you approve' })
    expect(programFact(program({ state: 'missing', install: 'brew install git-lfs' }))).toMatchObject({ state: 'missing', tone: 'failed', command: 'brew install git-lfs' })
    expect(programFact(program({ state: 'missing', optional: true }))).toMatchObject({ state: 'unknown', tone: undefined })
})

it('offers to check again only for what a person can put right', () => {
    const base = { programs: [program({ state: 'missing' }), program({ name: 'Tesseract', state: 'missing', optional: true })], needs: [] }
    expect(blockerText({ ...base, blocked_by: ['programs'] })).toMatchObject({ title: 'Git LFS is missing.', again: true })
    expect(blockerText({ ...base, blocked_by: ['system', 'programs'] })?.again).toBe(false)
    expect(blockerText({ ...base, blocked_by: [] })).toBeUndefined()
})

it('asks with everything a change would do', () => {
    const q = consequenceQuestion('Directory', 'remove', { confirm: 't', agents: 1, lifts_policy: true, turns_off: ['Alerts'], goes_on_without: ['Desk', 'Board'] })
    expect(q.confirm).toBe('Lift and remove')
    for (const part of ['1 agent loses it', 'Alerts can’t work without it and is turned off', 'Desk and Board go on']) expect(q.message).toContain(part)
})

it('knows the step of an install', () => {
    const review = {} as never
    expect(stepOf()).toBe(0)
    expect(stepOf({ state: 'fetching', review: null })).toBe(1)
    expect(stepOf({ state: 'failed', review: null })).toBe(1)
    expect(stepOf({ state: 'failed', review })).toBe(2)
    expect(stepOf({ state: 'ready', review })).toBe(3)
})

it('says nothing of a healthy plugin', () => {
    expect(healthFact({ state: 'ready' })).toEqual({})
    expect(healthFact({ state: 'failed', detail: 'x' }).tone).toBe('failed')
})
