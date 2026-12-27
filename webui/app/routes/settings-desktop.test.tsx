// @vitest-environment happy-dom
import { act } from 'react'
import { createRoot, type Root } from 'react-dom/client'
import { MemoryRouter } from 'react-router'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'

const mode = vi.hoisted(() => ({ current: 'desktop' as 'desktop' | 'desktop-remote' }))
const shell = vi.hoisted(() => ({
    settingsGet: vi.fn(async () => ({
        workspace: '/Users/sam/Vizier',
        close_to_tray: true,
        web_access: { enabled: false, allow_network: false, port: 9999 },
        updates: { check_on_start: true },
        base_url: null,
    })),
    onWebAccess: vi.fn(async () => () => {}),
    speech: { list: vi.fn(async () => []), onChange: vi.fn(async () => () => {}) },
    accounts: { certificates: vi.fn(async () => [{ id: 'home', host: 'home.lan:8080', sha256: 'AA:BB:CC:DD:EE:FF:00:11' }]) },
}))
vi.mock('../api/transport', async (actual) => ({
    ...(await actual<typeof import('../api/transport')>()),
    transport: {
        get authMode() {
            return mode.current
        },
        desktop: shell,
    },
}))

import { useAccounts } from '../stores/accounts'
import SettingsDesktop from './settings-desktop'

let host: HTMLDivElement
let root: Root

beforeEach(() => {
    Object.defineProperty(Element.prototype, 'animate', { value: undefined, configurable: true })
    ;(globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true
    host = document.body.appendChild(document.createElement('div'))
    root = createRoot(host)
    useAccounts.setState({
        active: 'local',
        accounts: [
            { id: 'local', kind: 'local', label: 'This computer', host: null, base_url: null, username: null, role: null, status: 'ready', reason: null, capabilities: null },
            { id: 'home', kind: 'server', label: 'home', host: 'home.lan:8080', base_url: 'https://home.lan:8080', username: 'sam', role: null, status: 'unreachable', reason: null, capabilities: null },
        ],
    })
})
afterEach(() => {
    act(() => root.unmount())
    host.remove()
})

async function draw() {
    await act(async () => {
        root.render(
            <MemoryRouter>
                <SettingsDesktop />
            </MemoryRouter>
        )
    })
}

describe('Settings › Desktop', () => {
    it('lists the accounts and trusted certificates, with the workspace and web access on this computer', async () => {
        mode.current = 'desktop'
        await draw()
        const text = host.textContent ?? ''
        expect(text).toContain('Accounts')
        expect(text).toContain('sam@home.lan:8080')
        expect(text).toContain('Unreachable')
        expect(text).toContain('Certificates')
        expect(text).toContain('SHA-256 AA:BB:CC:…:00:11')
        expect(text).toContain('Workspace')
        expect(text).toContain('Web access')
    })

    it('has no workspace, web access or address on a server account', async () => {
        mode.current = 'desktop-remote'
        await draw()
        const text = host.textContent ?? ''
        expect(text).toContain('Accounts')
        expect(text).toContain('Window')
        // The models are this computer's, whichever account is open.
        expect(text).toContain('On-device speech')
        expect(text).not.toContain('Workspace')
        expect(text).not.toContain('Web access')
        expect(text).not.toContain('Base URL')
    })
})
