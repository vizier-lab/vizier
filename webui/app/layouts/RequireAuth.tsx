import { useEffect, useState } from 'react'
import { Navigate, Outlet, useLocation } from 'react-router'
import { setupStatus } from '../api/endpoints/auth'
import { transport } from '../api/transport'
import { Disconnected } from '../screens/accounts/Disconnected'
import { SignInAgainPage } from '../screens/accounts/SignInAgain'
import { welcomeFirst } from '../lib/welcome'
import { activeAccount, useAccounts } from '../stores/accounts'
import { useSession } from '../stores/session'

/** Statuses a server account shows a page for instead of the app, while nobody is loaded. */
const CANNOT_SERVE = new Set(['unreachable', 'incompatible', 'certificate_changed', 'unavailable'])

/** Signed out → /login; a server with no users yet → /onboarding. */
export default function RequireAuth() {
    const { token, user, loading, load } = useSession()
    const [needsSetup, setNeedsSetup] = useState<boolean | null>(null)
    const account = useAccounts((s) => activeAccount(s))
    const first = welcomeFirst(user, useLocation())

    // The desktop app signs its person in itself, on this computer or on a server: there is no
    // token in the window and no login page.
    const desktop = transport.authMode === 'desktop'
    const remote = transport.authMode === 'desktop-remote'

    useEffect(() => {
        if (desktop || remote) {
            if (!user) void load()
        } else if (!token) {
            setupStatus()
                .then((s) => setNeedsSetup(s.needs_setup))
                .catch(() => setNeedsSetup(false))
        } else if (!user) {
            void load()
        }
        // A server account coming back (reconnected, signed in again) loads its person.
    }, [token, remote && account?.status]) // eslint-disable-line react-hooks/exhaustive-deps

    if (remote && account) {
        if (account.status === 'signed_out') return <SignInAgainPage account={account} />
        if (!user && CANNOT_SERVE.has(account.status)) return <Disconnected account={account} />
    }
    if (desktop || remote) return loading || !user ? null : first ? <Navigate to={first} replace /> : <Outlet />
    if (!token) {
        if (needsSetup === null) return null
        return <Navigate to={needsSetup ? '/onboarding' : '/login'} replace />
    }
    if (loading || !user) return null
    return first ? <Navigate to={first} replace /> : <Outlet />
}
