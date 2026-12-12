import { renderToString } from 'react-dom/server'
import { MemoryRouter } from 'react-router'
import { describe, expect, it } from 'vitest'
import { newDraft, toggleSelfManage } from '../../../lib/agentDraft'
import { saveMessage } from '../../../routes/agent-config'
import { customProblems } from '../../../routes/agent-new'
import { AgentSettings, sectionForTab, sectionOf } from './AgentSettings'

const page = (props: Partial<Parameters<typeof AgentSettings>[0]> = {}) =>
    renderToString(
        <MemoryRouter>
            <AgentSettings mode="edit" draft={newDraft('custom')} onDraft={() => {}} errors={{}} maySelfManage {...props} />
        </MemoryRouter>
    )

describe('Config as one page', () => {
    it('lays the sections out in order, with no tabs', () => {
        const html = page({ sharing: <p>people</p>, remove: <p>delete</p> })
        const order = ['Who it is', 'Model', 'What it can do', 'Who can use it', 'Advanced', 'Delete'].map((t) => html.indexOf(`>${t}<`))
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
    })

    it('shows self-management read-only to someone who may not change it', () => {
        const draft = { ...newDraft('custom'), selfManage: toggleSelfManage(true) }
        const html = page({ draft, maySelfManage: false, selfManageReadOnly: true })
        expect(html).toContain('Only someone who may manage this agent’s integrations can change this.')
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

    it('lists the addons the person may add, with the create page’s sections', () => {
        const kinds = [{ id: 'searxng', family: 'addon' as const, name: 'SearXNG', description: 'Search the web.', icon: '', fields: [{ key: 'url', label: 'URL', type: 'text', required: true }] }]
        const html = renderToString(
            <AgentSettings mode="create" draft={newDraft('custom')} onDraft={() => {}} errors={{}} maySelfManage kinds={kinds} permissions={['agents:integrations']} />
        )
        expect(html).toContain('SearXNG')
        expect(html).not.toContain('>Who can use it<')
        expect(html).not.toContain('>Delete<')
    })
})
