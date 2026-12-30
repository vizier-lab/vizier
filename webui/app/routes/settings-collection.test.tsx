// @vitest-environment happy-dom
import { act } from 'react'
import { createRoot, type Root } from 'react-dom/client'
import { MemoryRouter, Route, Routes } from 'react-router'
import { afterEach, beforeEach, expect, it, vi } from 'vitest'

const endpoint = vi.hoisted(() => ({ get: vi.fn(), create: vi.fn(), update: vi.fn(), remove: vi.fn() }))
vi.mock('../api/endpoints/collections', () => ({
    createCollection: endpoint.create,
    getCollection: endpoint.get,
    updateCollection: endpoint.update,
    deleteCollection: endpoint.remove,
}))
vi.mock('../api/transport', () => ({ isDesktop: false, transport: { authMode: 'http' } }))
vi.mock('../stores/toasts', () => ({ toast: { success: vi.fn(), error: vi.fn() } }))
vi.mock('../screens/agents/ModelSelect', () => ({
    ModelSelect: ({ provider, model, onChange }: { provider: string; model: string; onChange: (c: { provider: string; model: string }) => void }) => (
        <button type="button" onClick={() => onChange({ provider: 'openai', model: 'gpt' })}>
            {provider || 'Choose provider'} {model}
        </button>
    ),
}))

import SettingsCollection from './settings-collection'

const collection = {
    id: 'collection.abcd1234',
    name: 'Team models',
    models: [{ id: 'm-1', name: 'Everyday', kind: 'chat', steps: [{ provider: 'openai', model: 'gpt' }], rules: [], reader: null }],
    agents: 1,
    providers: 1,
    used_by: [{ id: 'a', name: 'Nancy', work: ['chat'], model: 'm-1' }],
    roles: [{ role_id: 'r', name: 'Chat' }],
    unavailable: [],
    created_at: '',
    updated_at: '',
}

let host: HTMLDivElement
let root: Root
const button = (name: string) => [...host.querySelectorAll('button')].find((b) => (b.textContent ?? '').includes(name))

beforeEach(async () => {
    endpoint.get.mockResolvedValue(collection)
    endpoint.update.mockResolvedValue({ ...collection, name: 'Our models' })
    endpoint.remove.mockResolvedValue(undefined)
    ;(globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true
    host = document.body.appendChild(document.createElement('div'))
    root = createRoot(host)
    await act(async () => {
        root.render(
            <MemoryRouter initialEntries={['/settings/collections/collection.abcd1234']}>
                <Routes>
                    <Route path="/settings/collections/:collectionId" element={<SettingsCollection />} />
                </Routes>
            </MemoryRouter>
        )
    })
})
afterEach(() => {
    act(() => root.unmount())
    host.remove()
})

it('saves a rename and reset the form on discard', async () => {
    const input = host.querySelector<HTMLInputElement>('input[aria-label="Collection name"]')!
    await act(async () => {
        const set = Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value')!.set!
        set.call(input, 'Our models')
        input.dispatchEvent(new Event('input', { bubbles: true }))
    })
    await act(async () => button('Save')!.click())
    expect(endpoint.update).toHaveBeenCalledWith(collection.id, { name: 'Our models', models: collection.models })
    expect(host.querySelector<HTMLInputElement>('input[aria-label="Collection name"]')!.value).toBe('Our models')

    await act(async () => {
        const set = Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value')!.set!
        set.call(input, 'Changed again')
        input.dispatchEvent(new Event('input', { bubbles: true }))
    })
    await act(async () => button('Discard')!.click())
    expect(host.querySelector<HTMLInputElement>('input[aria-label="Collection name"]')!.value).toBe('Our models')
})

it('names the using agents when deleting', async () => {
    await act(async () => button('Delete collection')!.click())
    expect(host.textContent).toContain('Nancy')
    expect(host.textContent).toContain('Used by Nancy')
})
