import { renderToString } from 'react-dom/server'
import { describe, expect, it } from 'vitest'
import { newDraft, toggleSelfManage } from '../../../lib/agentDraft'
import { offeredAbilities } from '../../../lib/guidedAbilities'
import { AbilitiesPage } from './AbilitiesPage'
import { Guided, pageForStep } from './Guided'

const kinds = [
    { id: 'http', family: 'addon' as const, name: 'HTTP', description: '', icon: '', fields: [] },
    { id: 'office', family: 'addon' as const, name: 'Office', description: '', icon: '', fields: [] },
    { id: 'metavizier', family: 'addon' as const, name: 'Metavizier', description: '', icon: '', fields: [], required_permission: 'metavizier', warning: 'It can manage agents for whoever asks.' },
    { id: 'shell', family: 'addon' as const, name: 'Shell', description: '', icon: '', fields: [], required_permission: 'agents:shell' },
]

const abilities = (permissions: string[], draft = newDraft('guided')) =>
    renderToString(<AbilitiesPage draft={draft} onDraft={() => {}} kinds={kinds} offered={offeredAbilities(kinds, permissions)} errors={{}} />)

describe('Guided', () => {
    it('opens on "Who is it?" with Back, Switch to Custom and Continue', () => {
        const html = renderToString(<Guided draft={newDraft('guided')} onDraft={() => {}} kinds={kinds} offered={[]} onBack={() => {}} onCustom={() => {}} onCreate={() => {}} />)
        expect(html).toContain('Who is it?')
        expect(html).toContain('1 of 3')
        expect(html).toContain('In one line')
        for (const label of ['Back', 'Switch to Custom', 'Continue']) expect(html).toContain(label)
    })

    it('sends old links into the matching page', () => {
        expect([pageForStep(null), pageForStep('models'), pageForStep('addons')]).toEqual([0, 1, 2])
    })

    it('does not offer running commands or managing agents to a role without them', () => {
        const html = abilities(['agents:create', 'agents:integrations'])
        expect(html).not.toContain('Run commands')
        expect(html).not.toContain('Look after your other agents')
        expect(html).toContain('Change its own connections')
    })

    it('leaves out addons and self-management for a role that may only create agents', () => {
        const html = abilities(['agents:create'])
        for (const label of ['Read the web', 'Work with documents', 'Change its own connections']) expect(html).not.toContain(label)
        expect(html).toContain('Listen and speak')
    })

    it('shows Metavizier’s own warning once it is ticked, and the MCP note under self-management', () => {
        let d = newDraft('guided')
        d = { ...d, addons: [...d.addons, { kind: 'metavizier', name: 'Metavizier', settings: {} }], selfManage: toggleSelfManage(true) }
        const html = abilities(['agents:create', 'agents:integrations', 'metavizier'], d)
        expect(html).toContain('It can manage agents for whoever asks.')
        expect(html).toContain('Local MCP servers run commands on the machine Vizier runs on.')
    })
})
