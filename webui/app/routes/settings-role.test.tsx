// @vitest-environment happy-dom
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
        { id: 'acme', name: 'Acme', origin: 'catalogue', kind: 'cloud', model_count: 1, connection: { status: 'connected' }, popular: false, fields: [] },
    ]),
}))
vi.mock('../api/endpoints/collections', () => ({ listCollections: vi.fn(async () => []) }))
vi.mock('../api/transport', () => ({ isDesktop: false, transport: { authMode: 'http' } }))
vi.mock('../stores/toasts', () => ({ toast: { success: vi.fn(), error: vi.fn() } }))

import SettingsRole from './settings-role'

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

const control = (label: string) => host.querySelector<HTMLElement>(`[aria-label="${label}"]`)

it('offers every provider or only chosen ones, and asks the model check as switches change', async () => {
    expect(host.textContent).toContain('Models')
    expect(control('Every provider')).toBeTruthy()
    await act(async () => control('Every provider')!.click())
    expect(control('Acme')).toBeTruthy()
    await act(async () => control('Acme')!.click())
    expect(auth.modelCheck).toHaveBeenCalledWith('r1', ['acme'])
    expect(host.textContent).toContain('Nancy')
    expect(host.textContent).toContain('Will stop')
})

it('saves the limit with the role', async () => {
    await act(async () => control('Every provider')!.click())
    const save = [...host.querySelectorAll('button')].find((b) => (b.textContent ?? '').trim() === 'Save')
    await act(async () => save?.click())
    expect(auth.updateRole).toHaveBeenCalledWith('r1', 'Limited', [], [])
})
