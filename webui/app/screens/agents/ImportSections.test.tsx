import { renderToString } from 'react-dom/server'
import { describe, expect, it } from 'vitest'
import type { ImportPlan } from '../../api/endpoints/agentFile'
import { startingDecisions } from '../../lib/importDraft'
import { ImportSections } from './ImportSections'

const plan = {
    file: { form: 'archive', bytes: 1, vizier_version: '0.18.0' },
    agent: { agent_id: 'pele', name: 'Pele', provider: 'dummyplug', model: 'dummyplug' },
    parts: {},
    model: { state: 'met' },
    integrations: [
        { name: 'brave', kind: 'brave_search', family: 'addon', needed: true, enabled: true, settings: {}, needs: ['api_key'], used_by: [], state: 'needs_key', missing: ['api_key'] },
        { name: 'github', kind: 'mcp_stdio', family: 'mcp', purpose: 'Reads issues', needed: true, enabled: true, settings: {}, needs: ['env.GITHUB_TOKEN'], used_by: [], state: 'needs_key', missing: ['env.GITHUB_TOKEN'] },
    ],
    secrets: [{ name: 'OPENWEATHER_KEY', needed: true, used_by: ['weather'], state: 'needs_value' }],
    schedules: [{ slug: 'digest', title: 'Weekly digest', instruction: 'x', schedule: { cron: '0 9 * * 1' }, active: true }],
    triggers: [],
    left_out: [],
    notes: [],
} as ImportPlan

const render = (decisions = startingDecisions(plan), errors: Record<string, string> = {}) =>
    renderToString(<ImportSections agentName="Pele" plan={plan} decisions={decisions} onDecisions={() => {}} errors={errors} />)

describe('ImportSections', () => {
    it('shows each requirement in its family’s section with what it needs', () => {
        const html = render()
        expect(html).toContain('id="import-addon"')
        expect(html).toContain('Needs its API key')
        expect(html).toContain('id="import-mcp"')
        expect(html).toContain('Needs its token')
        expect(html).not.toContain('id="import-channel"')
        expect(html).toContain('Needs a value')
        expect(html).toContain('Weekly digest')
    })

    it('marks a requirement ready once its key is given, and removed when taken out', () => {
        const decisions = startingDecisions(plan)
        decisions.integrations.brave = { action: 'keep', keys: { api_key: 'k' } }
        decisions.integrations.github = { action: 'removed' }
        const html = render(decisions)
        expect(html).not.toContain('Needs its API key')
        expect(html).toContain('Not imported')
    })
})
