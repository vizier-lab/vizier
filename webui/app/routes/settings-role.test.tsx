// @vitest-environment happy-dom
import { MotionGlobalConfig } from 'motion/react'
import { act } from 'react'
import { createRoot, type Root } from 'react-dom/client'
import { MemoryRouter, Route, Routes } from 'react-router'
import { afterEach, beforeEach, expect, it, vi } from 'vitest'

const auth = vi.hoisted(() => ({
    availablePermissions: vi.fn(),
    getRole: vi.fn(),
    updateRole: vi.fn(),
    createRole: vi.fn(),
    deleteRole: vi.fn(),
    modelCheck: vi.fn(),
}))
vi.mock('../api/endpoints/auth', () => auth)
vi.mock('../api/endpoints/catalogue', () => ({
    allProviders: vi.fn(async () => [
        { id: 'acme', name: 'Acme', origin: 'catalogue', kind: 'cloud', model_count: 1, connection: { status: 'connected', source: 'saved' }, popular: false, fields: [] },
        { id: 'other', name: 'Other', origin: 'catalogue', kind: 'cloud', model_count: 1, connection: { status: 'missing' }, popular: false, fields: [] },
    ]),
}))
vi.mock('../api/endpoints/collections', () => ({ listCollections: vi.fn(async () => [{ id: 'collection.1', name: 'Team models', models: [{}, {}], agents: 0, providers: 1 }]) }))
vi.mock('../api/transport', () => ({ isDesktop: false, transport: { authMode: 'http' } }))
vi.mock('../stores/toasts', () => ({ toast: { success: vi.fn(), error: vi.fn() } }))

import { ApiError } from '../api/client'
import SettingsRole from './settings-role'

MotionGlobalConfig.skipAnimations = true

let host: HTMLDivElement
let root: Root

beforeEach(async () => {
    auth.availablePermissions.mockResolvedValue([])
    auth.getRole.mockResolvedValue({ role_id: 'r1', name: 'Limited', permissions: [], is_system: false, created_at: '', people: 0, models: null })
    auth.updateRole.mockResolvedValue(undefined)
    auth.modelCheck.mockResolvedValue({ agents: [{ id: 'a1', name: 'Nancy', work: ['chat'], model: 'Everyday', state: 'will_stop' }] })
    ;(globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true
    host = document.body.appendChild(document.createElement('div'))
    root = createRoot(host)
    await act(async () => {
        root.render(
            <MemoryRouter initialEntries={['/settings/roles/r1']}>
                <Routes>
                    <Route path="/settings/roles/:roleId" element={<SettingsRole />} />
                </Routes>
            </MemoryRouter>
        )
    })
})
afterEach(() => {
    act(() => root.unmount())
    host.remove()
})

const choose = (text: string) =>
    act(async () => [...host.querySelectorAll<HTMLElement>('[aria-label="Which models"] button')].find((b) => b.textContent?.trim() === text)!.click())
const control = (label: string) => host.querySelector<HTMLElement>(`button[aria-label="${label}"], [role="switch"][aria-label="${label}"]`)

it('offers every provider or only chosen ones, and asks the model check as switches change', async () => {
    expect(host.textContent).toContain('Models')
    expect(control('Acme')).toBeNull()
    await choose('Only these')
    expect(control('Team models')).toBeTruthy()
    expect(control('Acme')).toBeTruthy()
    expect(control('Other')).toBeNull()
    expect(host.textContent).toContain('can’t choose a model for a new agent')
    await act(async () => control('Acme')!.click())
    expect(auth.modelCheck).toHaveBeenCalledWith('r1', ['acme'])
    expect(host.textContent).toContain('Nancy')
    expect(host.textContent).toContain('Will stop')
    expect(host.textContent).toContain('1 agent will stop.')
})

it('saves the limit with the role', async () => {
    await choose('Only these')
    const save = [...host.querySelectorAll('button')].find((b) => (b.textContent ?? '').trim() === 'Save')
    await act(async () => save?.click())
    expect(auth.updateRole).toHaveBeenCalledWith('r1', 'Limited', [], [])
})

it('says so when the role is gone', async () => {
    auth.getRole.mockRejectedValue(new ApiError(404, undefined, 'Not found'))
    await act(async () => root.unmount())
    root = createRoot(host)
    await act(async () => {
        root.render(
            <MemoryRouter initialEntries={['/settings/roles/gone']}>
                <Routes>
                    <Route path="/settings/roles/:roleId" element={<SettingsRole />} />
                </Routes>
            </MemoryRouter>
        )
    })
    expect(host.textContent).toContain('This role isn’t there')
})
