import { useEffect, useState } from 'react'
import { Outlet } from 'react-router'
import { serverStatus, type ServerStatus } from '../api/endpoints/auth'
import { AuthFrame } from './AuthFrame'

/** The Login and Onboarding frame, with the status of the server this window talks to. */
export default function AuthLayout() {
    const [status, setStatus] = useState<ServerStatus | null | 'down'>(null)

    useEffect(() => {
        serverStatus().then(setStatus, () => setStatus('down'))
    }, [])

    const live = status !== null && status !== 'down'
    return (
        <AuthFrame
            live={live}
            status={
                status === null
                    ? null
                    : status === 'down'
                      ? { tone: 'failed', text: 'Server unreachable' }
                      : { tone: 'live', text: `Server online · ${typeof location === 'undefined' ? '' : location.host} · v${status.version}` }
            }
        >
            <Outlet />
        </AuthFrame>
    )
}
