import { renderToString } from 'react-dom/server'
import { MemoryRouter } from 'react-router'
import { describe, expect, it } from 'vitest'
import { newDraft, toggleSelfManage } from '../../../lib/agentDraft'
import { saveMessage } from '../../../routes/agent-config'
import { customProblems } from '../../../routes/agent-new'
import { AgentSettings, foldOf, sectionForTab, sectionOf } from './AgentSettings'

const page = (props: Partial<Parameters<typeof AgentSettings>[0]> = {}) =>
    renderToString(
        <MemoryRouter>
            <AgentSettings mode="edit" draft={newDraft('custom')} onDraft={() => {}} errors={{}} maySelfManage {...props} />
        </MemoryRouter>
    )

describe('Config as one page', () => {
    it('lays the sections out in order, with no tabs', () => {
        const html = page({ sharing: <p>people</p>, remove: <p>Delete Talos</p> })
        const order = ['Who it is', 'Model', 'What it can do', 'Who can use it', 'Advanced', 'Delete Talos'].map((t) => html.indexOf(`>${t}<`))
        expect(order.every((i) => i > -1)).toBe(true)
        expect(order).toEqual([...order].sort((a, b) => a - b))
        expect(html).not.toContain('role="tab"')
    })

    it('says whether saving restarts the agent', () => {
        expect(saveMessage('Talos', true)).toBe('Saving restarts Talos. What it is doing now stops.')
        expect(saveMessage('Talos', false)).toBe('Saving doesn’t restart Talos.')
    })

    it('sends old tab links to the section that holds them now', () => {
        expect(sectionForTab('models')).toBe('model')
        expect(sectionForTab('prompt')).toBe('who')
        expect(sectionForTab('danger')).toBe('delete')
        expect(sectionForTab('nonsense')).toBeUndefined()
    })

    it('opens the section a problem is in', () => {
        expect(sectionOf('name')).toBe('who')
        expect(sectionOf('model')).toBe('model')
        expect(sectionOf('promptTimeout')).toBe('advanced')
        expect(sectionOf('addon:searxng')).toBe('addons')
        expect(sectionOf('dreamSchedule')).toBe('abilities')
        expect(sectionOf('embeddingModel')).toBe('advanced')
    })

    it('opens the fold or the ability a problem is in', () => {
        expect(foldOf('contextWindow')).toBe('limits')
        expect(foldOf('ttsSpeed')).toBe('voice')
        expect(foldOf('dreamSchedule')).toBe('dream')
        expect(foldOf('embeddingModel')).toBe('advanced')
        expect(foldOf('activity:scheduled')).toBe('activity:scheduled')
        expect(foldOf('name')).toBeUndefined()
    })

    it('lists what belongs to the agent itself under What it can do', () => {
        const html = page()
        for (const row of ['Listen and speak', 'Draw pictures', 'Learn from each chat', 'Tidy its memory in dreams', 'Change its own connections']) expect(html).toContain(row)
        expect(html).toContain('Web, documents, commands and more are addons')
        for (const row of ['Thinking effort', 'Other activities', 'Learning', 'Scheduled tasks', 'Triggers', 'Action review', 'Same as chat']) expect(html).toContain(row)
        // The old Models tab, with its one-choice indexer menu, is gone.
        expect(html).not.toContain('Indexer')
        expect(html).not.toContain('Memory index')
    })

    it('shows self-management read-only to someone who may not change it', () => {
        const draft = { ...newDraft('custom'), selfManage: toggleSelfManage(true) }
        const html = page({ draft, maySelfManage: false, selfManageReadOnly: true })
        expect(html).toContain('Only someone who may manage this agent’s connections can change this.')
    })
})

describe('Custom', () => {
    it('needs only a name and a model', () => {
        const blank = newDraft('custom')
        expect(Object.keys(customProblems(blank, []))).toEqual(expect.arrayContaining(['name', 'provider']))
        const named = { ...blank, form: { ...blank.form, name: 'Talos', agentId: 'talos', provider: 'anthropic', model: 'claude-sonnet-5-5' } }
        expect(customProblems(named, [])).toEqual({})
    })

    it('keeps a Guided answer when switched over, and drops its prompt requirement', () => {
        const fromGuided = { ...newDraft('guided'), origin: 'custom' as const }
        expect(customProblems(fromGuided, [])).not.toHaveProperty('systemPrompt')
    })

    it('lists only the chosen addons, with a way to the catalogue', () => {
        const kinds = [
            { id: 'http', family: 'addon' as const, name: 'HTTP', description: 'Fetch webpages.', icon: '', fields: [] },
            { id: 'searxng', family: 'addon' as const, name: 'SearXNG', description: 'Search the web.', icon: '', fields: [{ key: 'url', label: 'URL', type: 'text', required: true }] },
        ]
        const html = renderToString(
            <MemoryRouter>
                <AgentSettings mode="create" draft={newDraft('custom')} onDraft={() => {}} errors={{}} maySelfManage kinds={kinds} permissions={['agents:integrations']} />
            </MemoryRouter>
        )
        expect(html).toContain('Fetch webpages.')
        expect(html).toContain('Add addon')
        // Not chosen, so it waits in the catalogue rather than on the page.
        expect(html).not.toContain('Search the web.')
        expect(html).not.toContain('>Who can use it<')
    })
})
