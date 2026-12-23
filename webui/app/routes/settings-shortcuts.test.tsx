// @vitest-environment happy-dom
import { act } from 'react'
import { createRoot, type Root } from 'react-dom/client'
import { MemoryRouter } from 'react-router'
import { afterEach, beforeEach, expect, it, vi } from 'vitest'
import { useShortcuts } from '../stores/shortcuts'
import SettingsShortcuts from './settings-shortcuts'

vi.mock('../api/transport', () => ({ isDesktop: false, transport: { authMode: 'http' }, transportReady: Promise.resolve() }))
vi.mock('../screens/shared/NotificationsBell', () => ({ NotificationsBell: () => null }))

let host: HTMLDivElement
let root: Root

const text = () => host.textContent ?? ''
const button = (name: string) => [...host.querySelectorAll('button')].find((b) => (b.getAttribute('aria-label') ?? b.textContent)?.startsWith(name))
const click = (name: string) => act(() => button(name)!.click())
const press = (key: string, held: KeyboardEventInit = {}) => act(() => void document.body.dispatchEvent(new KeyboardEvent('keydown', { key, bubbles: true, cancelable: true, ...held })))
const keysOf = (id: 'switch-theme' | 'toggle-sidebar' | 'search') => useShortcuts.getState().changed[id]

beforeEach(() => {
    ;(globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true
    Object.defineProperty(Element.prototype, 'animate', { value: undefined, configurable: true })
    useShortcuts.setState({ changed: {}, problem: null })
    host = document.body.appendChild(document.createElement('div'))
    root = createRoot(host)
    act(() =>
        root.render(
            <MemoryRouter>
                <SettingsShortcuts />
            </MemoryRouter>
        )
    )
})
afterEach(() => {
    act(() => root.unmount())
    host.remove()
})

it('lists what a browser can have', () => {
    expect(text()).toContain('Always the same')
    expect(text()).not.toContain('Open Companion')
    expect(text()).not.toContain('New app')
    expect(button('Reset all')).toBeUndefined()
})

it('saves new keys as they are pressed, and resets them', () => {
    click('Switch theme')
    expect(text()).toContain('Press keys')
    press('Control', { ctrlKey: true })
    expect(text()).not.toContain('Press keys')
    press('j', { ctrlKey: true })
    expect(keysOf('switch-theme')).toBe('mod+j')
    expect(text()).toContain('Set by you')
    click('Reset all')
    expect(keysOf('switch-theme')).toBeUndefined()
})

it('asks before taking another shortcut’s keys', () => {
    click('Switch theme')
    press('b', { ctrlKey: true })
    expect(text()).toContain('Ctrl B is already “Hide or show the sidebar”')
    expect(keysOf('switch-theme')).toBeUndefined()
    click('Use it here')
    expect(keysOf('switch-theme')).toBe('mod+b')
    expect(keysOf('toggle-sidebar')).toBeNull()
})

it('says why keys can’t be used, and Escape leaves them as they were', () => {
    click('Search: Ctrl K')
    press('p')
    expect(text()).toContain('P is used for typing')
    press('Enter', { ctrlKey: true })
    expect(text()).toContain('always “Send after this reply”')
    press('Escape')
    expect(text()).not.toContain('always “')
    expect(keysOf('search')).toBeUndefined()
})
