import { create } from 'zustand'
import { setToken, setFilesCookie, getToken, setUnauthorizedHandler, redirectToLogin } from '../api/client'
import { transport, transportReady, type AccountsView, type DesktopState } from '../api/transport'
import { currentUser, login as apiLogin, type CurrentUser } from '../api/endpoints/auth'
import { clearRecent } from '../screens/search/recent'
import { endRemote } from './ending'

type SessionStore = {
    token: string | null
    user: CurrentUser | null
    loading: boolean
    login: (username: string, password: string) => Promise<void>
    load: () => Promise<void>
    signOut: () => void
    can: (permission: string) => boolean
}

export const useSession = create<SessionStore>()((set, get) => ({
    token: typeof window === 'undefined' ? null : getToken(),
    user: null,
    loading: true,

    login: async (username, password) => {
        if (transport.authMode === 'desktop-remote') {
            // The shell signs in and keeps the session; the window never sees it (FR-007).
            const accounts = transport.desktop!.accounts
            const { active } = await accounts.list()
            if (active) await accounts.signIn(active, password)
            await get().load()
            return
        }
        const { token } = await apiLogin(username, password)
        setToken(token)
        set({ token })
        await get().load()
    },

    load: async () => {
        await transportReady
        if (transport.authMode === 'desktop') {
            // The shell signs the bound owner in; wait for the engine, then read who that is.
            const shell = transport.desktop!
            const ready = (s: DesktopState) => s.state === 'ready' || s.state === 'degraded'
            if (!ready(await shell.state())) {
                await new Promise<void>((resolve) => {
                    void shell.onState((s) => ready(s) && resolve())
                })
            }
            try {
                set({ user: await currentUser(), token: null, loading: false })
            } catch {
                set({ user: null, loading: false })
            }
            return
        }
        if (transport.authMode === 'desktop-remote') {
            // Wait until the shell has tried the server; only a ready account has a person to read.
            const accounts = transport.desktop!.accounts
            const settled = (v: AccountsView) => v.accounts.find((a) => a.id === v.active)?.status !== 'starting'
            let view = await accounts.list()
            if (!settled(view)) {
                view = await new Promise<AccountsView>((resolve) => {
                    void accounts.onChange((v) => settled(v) && resolve(v))
                })
            }
            const ready = view.accounts.find((a) => a.id === view.active)?.status === 'ready'
            try {
                set({ user: ready ? await currentUser() : null, token: null, loading: false })
            } catch {
                set({ user: null, loading: false })
            }
            return
        }
        if (!getToken()) {
            set({ user: null, token: null, loading: false })
            return
        }
        // A session from before the cookie, or a browser that dropped it.
        setFilesCookie(getToken())
        try {
            set({ user: await currentUser(), token: getToken(), loading: false })
        } catch {
            set({ user: null, loading: false })
        }
    },

    signOut: () => {
        if (transport.authMode === 'desktop') return
        if (transport.authMode === 'desktop-remote') {
            // The shell forgets the session and moves to another account; the page then reloads there.
            const accounts = transport.desktop!.accounts
            void accounts.list().then(async ({ active }) => {
                if (!active || !(await endRemote({ kind: 'sign_out' }))) return
                set({ user: null })
                await accounts.signOut(active)
                location.replace('/')
            })
            return
        }
        const who = get().user?.user_id
        if (who) clearRecent(who)
        setToken(null)
        set({ token: null, user: null })
    },

    can: (permission) => !!get().user?.permissions.includes(permission),
}))

setUnauthorizedHandler(() => {
    // In the app on a server, the shell has already marked the account signed out; the window
    // asks for its password where it is, instead of leaving for a browser sign-in page.
    if (transport.authMode === 'desktop-remote') {
        useSession.setState({ user: null })
        return
    }
    useSession.getState().signOut()
    if (typeof location !== 'undefined') redirectToLogin()
})
