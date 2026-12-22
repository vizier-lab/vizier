// @vitest-environment happy-dom
import { beforeEach, describe, expect, it, vi } from 'vitest'

const { accounts, mode } = vi.hoisted(() => ({
    accounts: {
        list: vi.fn(),
        signIn: vi.fn(),
        signOut: vi.fn(),
        onChange: vi.fn(async (_fn: (v: unknown) => void) => () => {}),
    },
    mode: { current: 'desktop-remote' as 'http' | 'desktop' | 'desktop-remote' },
}))

vi.mock('../api/transport', async (actual) => ({
    ...(await actual<typeof import('../api/transport')>()),
    transportReady: Promise.resolve(),
    transport: {
        get authMode() {
            return mode.current
        },
        desktop: { accounts },
    },
}))
vi.mock('../api/endpoints/auth', () => ({
    login: vi.fn(async () => ({ token: 'browser-token' })),
    currentUser: vi.fn(async () => ({ user_id: 'u1', username: 'sam', permissions: [] })),
}))

import * as auth from '../api/endpoints/auth'
import { TOKEN_KEY } from '../api/transport/common'
import { useSession } from './session'

const server = (status: string) => ({
    active: 'srv',
    accounts: [{ id: 'srv', kind: 'server', label: 'team', host: 'team', username: 'sam', role: null, status, reason: null, capabilities: null }],
})

/** A working store: Node's own `localStorage` stub does nothing without a file. */
function memoryStorage(): Storage {
    const items = new Map<string, string>()
    return {
        get length() {
            return items.size
        },
        clear: () => items.clear(),
        getItem: (k) => items.get(k) ?? null,
        key: (i) => [...items.keys()][i] ?? null,
        removeItem: (k) => void items.delete(k),
        setItem: (k, v) => void items.set(k, String(v)),
    }
}

beforeEach(() => {
    vi.clearAllMocks()
    vi.stubGlobal('localStorage', memoryStorage())
    mode.current = 'desktop-remote'
    useSession.setState({ user: null, token: null, loading: true })
})

describe('the session in the app on a server', () => {
    it('signs in through the shell and keeps no token in the window', async () => {
        accounts.list.mockResolvedValue(server('ready'))
        accounts.signIn.mockResolvedValue({})
        await useSession.getState().login('sam', 'pw')
        expect(accounts.signIn).toHaveBeenCalledWith('srv', 'pw')
        expect(auth.login).not.toHaveBeenCalled()
        expect(useSession.getState().user?.username).toBe('sam')
        expect(localStorage.getItem(TOKEN_KEY)).toBeNull()
        expect(useSession.getState().token).toBeNull()
    })

    it('has no person while the account is signed out', async () => {
        accounts.list.mockResolvedValue(server('signed_out'))
        await useSession.getState().load()
        expect(auth.currentUser).not.toHaveBeenCalled()
        expect(useSession.getState()).toMatchObject({ user: null, loading: false })
    })

    it('waits for the shell to finish connecting', async () => {
        accounts.list.mockResolvedValue(server('starting'))
        let announce: (v: unknown) => void = () => {}
        accounts.onChange.mockImplementation(async (fn: (v: unknown) => void) => {
            announce = fn
            return () => {}
        })
        const loading = useSession.getState().load()
        await Promise.resolve()
        await Promise.resolve()
        announce(server('ready'))
        await loading
        expect(useSession.getState().user?.username).toBe('sam')
    })
})

describe('the session in a browser', () => {
    it('keeps the browser token, as before', async () => {
        mode.current = 'http'
        await useSession.getState().login('sam', 'pw')
        expect(auth.login).toHaveBeenCalled()
        expect(localStorage.getItem(TOKEN_KEY)).toBe('browser-token')
        expect(accounts.signIn).not.toHaveBeenCalled()
    })
})
