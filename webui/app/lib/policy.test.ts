import { describe, expect, it } from 'vitest'
import type { ConnectionPolicy } from '../api/endpoints/installIntegrations'
import { effectText, entered, hold, toPolicy, withAvailability } from './policy'

const held = { hold: 'locked' as const, value: '${global:secret:KEY}' }
const everyone: ConnectionPolicy = { all: { availability: 'default', settings: { api_key: held } }, chosen: {} }
const some: ConnectionPolicy = { all: {}, chosen: { availability: 'required', settings: {}, agents: ['iris'] } }

describe('a policy in its form', () => {
    it('comes back as it was', () => {
        for (const policy of [everyone, some]) {
            const again = entered(toPolicy(policy, entered(policy, true)), true)
            expect(again).toEqual(entered(policy, true))
        }
    })

    it('shows the agents picked, and keeps the rule for the others', () => {
        const both = { all: everyone.all, chosen: some.chosen }
        const form = entered(both, true)
        expect(form).toMatchObject({ who: 'chosen', availability: 'required', agents: ['iris'] })
        expect(toPolicy(both, form).all).toEqual(everyone.all)
    })

    it('moves a rule from everyone to the agents picked rather than copying it', () => {
        const moved = toPolicy(everyone, { ...entered(everyone, true), who: 'chosen', agents: ['iris'] })
        expect(moved.all).toEqual({})
        expect(moved.chosen).toMatchObject({ availability: 'default', agents: ['iris'], settings: { api_key: held } })
    })

    it('keeps the settings when the list changes who has it, and when it is off', () => {
        expect(withAvailability(everyone, 'required').all).toEqual({ availability: 'required', settings: { api_key: held } })
        expect(withAvailability(some, 'available').chosen.availability).toBe('available')
        expect(entered(everyone, false).availability).toBe('off')
        expect(toPolicy(everyone, entered(everyone, false)).all).toEqual({ availability: 'available', settings: { api_key: held } })
    })

    it('gives a held setting a value and takes it away again', () => {
        const field = { key: 'count', label: 'Count', type: 'number', default: 10 }
        const set = hold({}, field, 'default')
        expect(set).toEqual({ count: { hold: 'default', value: 10 } })
        expect(hold(set, field, 'locked')).toEqual({ count: { hold: 'locked', value: 10 } })
        expect(hold(set, field, 'agent')).toEqual({})
    })

    it('says who is new to it', () => {
        const form = entered(everyone, true)
        expect(effectText(form, 14, 3)).toBe('Applies to 14 agents from the next turn. 3 are new to it.')
        expect(effectText(form, 1, 0)).toBe('Applies to 1 agent from the next turn.')
        expect(effectText({ ...form, availability: 'off' })).toContain('No agent')
    })
})
