// @vitest-environment happy-dom
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'

const accounts = vi.hoisted(() => ({ switch: vi.fn(), list: vi.fn(), onChange: vi.fn(async () => () => {}) }))
vi.mock('../api/transport', async (actual) => ({
    ...(await actual<typeof import('../api/transport')>()),
    transportReady: Promise.resolve(),
    transport: { authMode: 'desktop', desktop: { accounts } },
}))
vi.mock('./toasts', () => ({ toast: { error: vi.fn() } }))

import type { Account } from '../api/transport'
import { landing, routeRecorder, useAccounts } from './accounts'

const account = (id: string, status: Account['status'] = 'ready'): Account => ({
    id,
    kind: id === 'local' ? 'local' : 'server',
    label: id,
    host: id === 'local' ? null : `${id}.example.com`,
    base_url: id === 'local' ? null : `https://${id}.example.com`,
    username: 'sam',
    role: null,
    status,
    reason: null,
    capabilities: null,
})

const replace = vi.fn()

beforeEach(() => {
    vi.clearAllMocks()
    vi.stubGlobal('location', { ...location, replace })
    useAccounts.setState({ active: 'local', accounts: [account('local'), account('team'), account('work', 'signed_out')], switching: null, dialog: null })
})
afterEach(() => vi.unstubAllGlobals())

describe('switching accounts', () => {
    it('switches through the shell, then reloads on the page the account was left on', async () => {
        accounts.switch.mockResolvedValue({ route: '/atlas/chat/abc' })
        await useAccounts.getState().switchTo('team')
        expect(accounts.switch).toHaveBeenCalledWith('team')
        expect(replace).toHaveBeenCalledWith('/atlas/chat/abc')
    })

    it('asks for the password of a signed-out account instead of switching', async () => {
        await useAccounts.getState().switchTo('work')
        expect(accounts.switch).not.toHaveBeenCalled()
        expect(useAccounts.getState().dialog).toEqual({ kind: 'sign_in', id: 'work' })
    })

    it('asks for the password when the shell finds the session gone', async () => {
        accounts.switch.mockRejectedValue({ code: 'signed_out', message: 'Sign in to team again' })
        await useAccounts.getState().switchTo('team')
        expect(replace).not.toHaveBeenCalled()
        expect(useAccounts.getState()).toMatchObject({ switching: null, dialog: { kind: 'sign_in', id: 'team' } })
    })

    it('does nothing for the account already open', async () => {
        await useAccounts.getState().switchTo('local')
        expect(accounts.switch).not.toHaveBeenCalled()
    })

    it('lands only on a page of this app', () => {
        expect(landing('/settings/desktop')).toBe('/settings/desktop')
        expect(landing('')).toBe('/')
        expect(landing(null)).toBe('/')
        expect(landing('//evil.example')).toBe('/')
        expect(landing('https://evil.example')).toBe('/')
    })
})

describe('remembering the page', () => {
    it('saves at most once a second, keeping the last page', () => {
        vi.useFakeTimers()
        const saved: string[] = []
        const record = routeRecorder((r) => saved.push(r))
        record('/a')
        record('/b')
        record('/c')
        expect(saved).toEqual(['/a'])
        vi.advanceTimersByTime(1000)
        expect(saved).toEqual(['/a', '/c'])
        vi.useRealTimers()
    })
})
