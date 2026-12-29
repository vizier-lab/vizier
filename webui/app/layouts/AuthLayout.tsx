import { useEffect, useState } from 'react'
import { Outlet, useLocation } from 'react-router'
import { serverStatus, type ServerStatus } from '../api/endpoints/auth'
import { AuthFrame, type AuthStatus } from './AuthFrame'

/** Whether the server this window talks to answers, asked again when the device is back online. */
export function useServerLine(): { live: boolean; status: AuthStatus } {
    const [answer, setAnswer] = useState<ServerStatus | null | 'down'>(null)

    useEffect(() => {
        const ask = () => void serverStatus().then(setAnswer, () => setAnswer('down'))
        const lost = () => setAnswer('down')
        ask()
        window.addEventListener('online', ask)
        window.addEventListener('offline', lost)
        return () => {
            window.removeEventListener('online', ask)
            window.removeEventListener('offline', lost)
        }
    }, [])

    if (answer === null) return { live: false, status: null }
    if (answer === 'down') return { live: false, status: { tone: 'failed', text: 'Server unreachable' } }
    return { live: true, status: { tone: 'live', text: `Server online · ${typeof location === 'undefined' ? '' : location.host} · v${answer.version}` } }
}

/** The Login and Onboarding frame, with the status of the server this window talks to. */
export default function AuthLayout() {
    const { pathname } = useLocation()
    return (
        <AuthFrame {...useServerLine()} arriving={pathname === '/onboarding'}>
            <Outlet />
        </AuthFrame>
    )
}
