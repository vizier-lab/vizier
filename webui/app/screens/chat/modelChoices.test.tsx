// @vitest-environment happy-dom
import { Picker, type EffortControl, type PickerSection } from '@vizier/design'
import { act, type ComponentProps, type ReactElement } from 'react'
import { createRoot, type Root } from 'react-dom/client'
import { renderToString } from 'react-dom/server'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'

const catalogue = vi.hoisted(() => ({ providers: vi.fn(), models: vi.fn() }))
vi.mock('../../lib/catalogue', () => ({
    loadProviders: catalogue.providers,
    loadModels: catalogue.models,
    logoOf: () => ({}),
}))

import type { ChatChoice } from '../../lib/modelOverride'
import { levelInForce, modelList, useModelChoices, type AgentModel, type ModelChoice, type ModelChoices } from './modelChoices'

;(globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true

const provider = (id: string, name: string) => ({
    id, name, origin: 'catalogue', kind: 'cloud', dialect: 'openai_chat', logo: null, logo_full_color: false,
    model_count: 1, connection: { status: 'connected', source: 'saved' }, popular: false, fields: [],
})
const model = (id: string, name: string, effort: string[] = []) => ({ id, name, default: false, limit: {}, caps: { effort }, status: 'active' })

const own: AgentModel = { provider: 'acme', model: 'house', effort: 'high' }

let root: Root
let models: ModelChoices
const onChange = vi.fn<(choice: ChatChoice | null) => void>()

function Opened() {
    models = useModelChoices(null, own)
    return <Picker {...list()} />
}

function Probe({ value, agent }: { value: ChatChoice | null; agent: AgentModel }) {
    models = useModelChoices(value, agent)
    return null
}
const show = (value: ChatChoice | null, agent: AgentModel = own) => act(async () => root.render(<Probe value={value} agent={agent} />))
const list = () => modelList(models, onChange)
const items = () => (list().sections as PickerSection<ModelChoice>[]).flatMap((s) => s.items)
const foot = () => (list().footer as ReactElement<ComponentProps<typeof EffortControl>>).props

beforeEach(() => {
    catalogue.providers.mockResolvedValue([provider('acme', 'Acme'), provider('zed', 'Zed')])
    catalogue.models.mockImplementation(async (id: string) =>
        id === 'acme' ? [model('fast', 'Fast', ['low', 'high'])] : [model('slow', 'Slow', ['low']), model('fast-2', 'Fast two')]
    )
    root = createRoot(document.createElement('div'))
})
afterEach(async () => {
    await act(async () => root.unmount())
    vi.clearAllMocks()
})

describe('the list of models for a conversation', () => {
    it('opens on the provider in use and lists the agent’s own model even when the catalogue lacks it', async () => {
        await show(null)
        expect(list().rail?.value).toBe('acme')
        expect(items().map((c) => c.model)).toEqual(['house', 'fast'])
        expect(list().selectedKey).toBe('acme/house')
    })

    it('moves to another provider where scrolling into view returns a promise, as browsers now do', async () => {
        const before = Element.prototype.scrollIntoView
        Element.prototype.scrollIntoView = (() => Promise.resolve()) as unknown as typeof before
        const host = document.body.appendChild(document.createElement('div'))
        const opened = createRoot(host)
        await act(async () => opened.render(<Opened />))
        for (const name of ['Zed', 'Acme']) await act(async () => host.querySelector<HTMLElement>(`[aria-label="${name}"]`)!.click())
        expect(host.querySelector('[aria-label="Acme"]')?.getAttribute('aria-selected')).toBe('true')
        await act(async () => opened.unmount())
        host.remove()
        Element.prototype.scrollIntoView = before
    })

    it('lists a local server only once it is set up or in use', async () => {
        const local = { ...provider('ollama', 'Ollama'), kind: 'local', connection: { status: 'missing', source: null } }
        catalogue.providers.mockResolvedValue([provider('acme', 'Acme'), local])
        await show(null)
        expect(models.providers.map((p) => p.id)).toEqual(['acme'])
        await show(null, { provider: 'ollama', model: 'llama' })
        expect(models.providers.map((p) => p.id)).toContain('ollama')
    })

    it('has no rail with a single provider', async () => {
        catalogue.providers.mockResolvedValue([provider('acme', 'Acme')])
        await show(null)
        expect(list().rail).toBeUndefined()
    })

    it('searches every provider, whichever one is on show', async () => {
        await show(null)
        await act(async () => models.setQuery('fast'))
        expect(items().map((c) => `${c.provider}/${c.model}`)).toEqual(['acme/fast', 'zed/fast-2'])
        expect(list().rail?.value).toBeUndefined()
    })

    it('puts the model in use first, in its provider and in a search', async () => {
        await show({ model: { provider: 'zed', model: 'fast-2' } })
        expect(items().map((c) => c.model)).toEqual(['fast-2', 'slow'])
        await act(async () => models.setQuery('fast'))
        expect(items().map((c) => c.model)).toEqual(['fast-2', 'fast'])
        await act(async () => models.reset())
        await show({ model: { provider: 'zed', model: 'slow' } })
        expect(items().map((c) => c.model)).toEqual(['slow', 'fast-2'])
    })

    it('goes back to the agent’s model without losing the chosen effort', async () => {
        await show({ model: { provider: 'zed', model: 'slow' }, effort: 'low' })
        await act(async () => models.setTab('acme'))
        await act(async () => list().onSelect(items()[0]))
        expect(onChange).toHaveBeenLastCalledWith({ effort: 'low' })
    })

    it('resets the model and the effort together, and only when something was changed', async () => {
        await show(null)
        expect(foot().onReset).toBeUndefined()
        await show({ effort: 'low' })
        await act(async () => foot().onReset?.())
        expect(onChange).toHaveBeenLastCalledWith(null)
    })

    it('shows collections in the provider rail, with the real model or Chosen per message', async () => {
        const collection = { ...provider('collection.abcd1234', 'Everyday team'), origin: 'collection', dialect: null }
        catalogue.providers.mockResolvedValue([provider('acme', 'Acme'), collection])
        catalogue.models.mockImplementation(async (id: string) =>
            id === collection.id
                ? [
                      { ...model('m-1', 'Plain'), runs_on: 'Claude Haiku' },
                      { ...model('m-2', 'Routed'), routed: true },
                  ]
                : [model('fast', 'Fast')]
        )
        await show(null)
        expect(models.providers.map((p) => p.id)).toContain('collection.abcd1234')
        await act(async () => models.setTab('collection.abcd1234'))
        expect(items().map((c) => c.name)).toEqual(['Plain', 'Routed'])
        const view = modelList(models, onChange)
        const render = view.renderItem as (choice: ModelChoice, meta: { query: string }) => ReactElement
        const plain = renderToString(render(items()[0], { query: '' }))
        const routed = renderToString(render(items()[1], { query: '' }))
        expect(plain).toContain('Claude Haiku')
        expect(routed).toContain('Chosen per message')
    })

    it('shows the level the model in use will run at', async () => {
        await show({ model: { provider: 'zed', model: 'slow' } })
        // The agent's High isn't offered there; the nearest lower level is.
        expect(levelInForce(models)).toBe('Low')
        expect(foot().value).toBe('low')
        expect(foot().note).toBeTruthy()
        await show({ model: { provider: 'zed', model: 'fast-2' } })
        expect(levelInForce(models)).toBeUndefined()
        expect(foot().levels).toEqual([])
    })
})
