import { describe, expect, it } from 'vitest'
import { newDraft } from './agentDraft'
import { chooseArtist, guidedStart, hasAbility, offeredAbilities, setAbility } from './guidedAbilities'

const kinds = [
    { id: 'http', name: 'HTTP' },
    { id: 'office', name: 'Office' },
    { id: 'metavizier', name: 'Metavizier', required_permission: 'metavizier' },
    { id: 'shell', name: 'Shell', required_permission: 'agents:shell' },
]

describe('Guided abilities', () => {
    it('ticks reading the web and documents at the start', () => {
        const d = newDraft('guided')
        expect(hasAbility(d, 'web')).toBe(true)
        expect(hasAbility(d, 'docs')).toBe(true)
        expect(hasAbility(d, 'voice')).toBe(false)
    })

    it('turns abilities into addons, form fields and grants', () => {
        let d = newDraft('guided')
        d = setAbility(d, 'shell', true, kinds)
        d = setAbility(d, 'voice', true)
        d = setAbility(d, 'dream', true)
        d = setAbility(d, 'self', true)
        d = setAbility(d, 'web', false)
        expect(d.addons.map((a) => a.kind)).toEqual(['office', 'shell'])
        expect([d.form.tts, d.form.stt, d.form.dreamEnabled]).toEqual([true, true, true])
        expect(d.selfManage).toEqual({ addon: true, channel: true, mcp: true })
    })

    it('starts a new agent learning from its chats, which can be unticked', () => {
        const d = newDraft('guided')
        expect([hasAbility(d, 'learn'), hasAbility(d, 'dream')]).toEqual([true, false])
        expect(setAbility(d, 'learn', false).form.reflectionEnabled).toBe(false)
    })

    it('fills in the usual model of who draws', () => {
        const d = chooseArtist(setAbility(newDraft('guided'), 'draw', true), 'openai')
        expect([d.form.imageGen, d.form.imageGenModel]).toEqual([true, 'dall-e-3'])
    })

    it('offers only what the role allows', () => {
        const create = offeredAbilities(kinds, ['agents:create'])
        expect(create).toEqual(['voice', 'draw', 'learn', 'dream'])
        expect(guidedStart(newDraft('guided'), create).addons).toEqual([])
        const all = offeredAbilities(kinds, ['agents:create', 'agents:integrations', 'metavizier', 'agents:shell'])
        expect(all).toEqual(['web', 'docs', 'voice', 'draw', 'learn', 'dream', 'self', 'agents', 'shell'])
        expect(offeredAbilities(kinds, ['agents:integrations'])).not.toContain('shell')
    })

    it('offers voice only when the build has local speech', () => {
        expect(offeredAbilities(kinds, ['agents:create'], (c) => c === 'provider/media')).toContain('voice')
        expect(offeredAbilities(kinds, ['agents:create'], () => false)).toEqual(['draw', 'learn', 'dream'])
    })
})
