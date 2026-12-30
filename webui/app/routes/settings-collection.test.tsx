// @vitest-environment happy-dom
import { MotionGlobalConfig } from 'motion/react'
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
vi.mock('../lib/access', () => ({ PERMISSIONS: { roles: 'roles' }, useCan: () => true }))
vi.mock('../lib/catalogue', () => ({ invalidateCatalogue: vi.fn(), logoOf: () => ({}) }))
vi.mock('../screens/providers/RealModelPicker', () => ({
    useRealModels: () => ({ providers: [], choices: [], loading: false, failed: false }),
    RealModelPicker: ({ slot }: { slot: EditorSlot }) => (
        <button type="button" aria-label={slot.label} onClick={() => slot.onChange({ provider: 'openai', model: 'gpt' })}>
            {slot.value?.model}
        </button>
    ),
}))

import type { EditorSlot } from '@vizier/design'
import { ApiError } from '../api/client'
import SettingsCollection from './settings-collection'

MotionGlobalConfig.skipAnimations = true

const collection = {
    id: 'collection.abcd1234',
    name: 'Team models',
    models: [{ id: 'm-1', name: 'Everyday', kind: 'chat', steps: [{ provider: 'openai', model: 'gpt' }], rules: [], reader: null }],
    agents: 1,
    providers: 1,
    used_by: [{ id: 'a', name: 'Nancy', work: ['chat'], models: [{ id: 'm-1', name: 'Everyday' }] }],
    roles: [{ role_id: 'r', name: 'Chat' }],
    unavailable: [],
    created_at: '',
    updated_at: '',
}

let host: HTMLDivElement
let root: Root
const button = (name: string) => [...document.querySelectorAll('button')].find((b) => (b.textContent ?? '').trim() === name)

const type = (label: string, value: string) =>
    act(async () => {
        const input = host.querySelector<HTMLInputElement>(`input[aria-label="${label}"]`)!
        Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value')!.set!.call(input, value)
        input.dispatchEvent(new Event('input', { bubbles: true }))
    })
const nameField = () => host.querySelector<HTMLInputElement>('input[aria-label="Collection name"]')!
const open = (id: string) =>
    act(async () => {
        root.render(
            <MemoryRouter initialEntries={[`/settings/collections/${id}`]}>
                <Routes>
                    <Route path="/settings/collections/:collectionId" element={<SettingsCollection />} />
                    <Route path="/settings/providers" element={<p>All providers</p>} />
                </Routes>
            </MemoryRouter>
        )
    })

beforeEach(() => {
    vi.clearAllMocks()
    endpoint.get.mockResolvedValue(collection)
    endpoint.update.mockResolvedValue({ ...collection, name: 'Our models' })
    endpoint.remove.mockResolvedValue(undefined)
    ;(globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true
    host = document.body.appendChild(document.createElement('div'))
    root = createRoot(host)
})
afterEach(() => {
    act(() => root.unmount())
    host.remove()
})

it('saves a rename and resets the form on discard', async () => {
    await open(collection.id)
    expect(button('Save')).toBeUndefined()
    await type('Collection name', 'Our models')
    await act(async () => button('Save')!.click())
    expect(endpoint.update).toHaveBeenCalledWith(collection.id, { name: 'Our models', models: collection.models }, false)
    expect(nameField().value).toBe('Our models')

    await type('Collection name', 'Changed again')
    await act(async () => button('Discard')!.click())
    expect(nameField().value).toBe('Our models')
})

it('names the using agents before deleting, then confirms to the server', async () => {
    await open(collection.id)
    await act(async () => button('Delete Team models')!.click())
    expect(document.body.textContent).toContain('Nancy')
    expect(endpoint.remove).not.toHaveBeenCalled()
    await act(async () => button('Delete collection')!.click())
    expect(endpoint.remove).toHaveBeenCalledWith(collection.id, true)
    expect(host.textContent).toContain('All providers')
})

it('asks before a save that stops an agent', async () => {
    endpoint.update.mockRejectedValueOnce(new ApiError(409, 'IN_USE', 'In use', { agents: [{ id: 'a', name: 'Nancy' }] }))
    await open(collection.id)
    await type('Collection name', 'Our models')
    await act(async () => button('Save')!.click())
    expect(document.body.textContent).toContain('Save without a model in use?')
    await act(async () => button('Save without it')!.click())
    expect(endpoint.update).toHaveBeenLastCalledWith(collection.id, { name: 'Our models', models: collection.models }, true)
})

it('says what a new collection still needs', async () => {
    await open('new')
    expect(host.textContent).toContain('Give the collection a name.')
    expect((button('Create collection') as HTMLButtonElement).disabled).toBe(true)
    await type('Collection name', 'Team models')
    expect(host.textContent).toContain('Every model needs a name.')
})

it('says so when the collection is gone', async () => {
    endpoint.get.mockRejectedValue(new ApiError(404, undefined, 'Not found'))
    await open('collection.gone')
    expect(host.textContent).toContain('This collection isn’t there')
})
