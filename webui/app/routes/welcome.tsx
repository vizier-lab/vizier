import { Navigate } from 'react-router'
import { AuthFrame } from '../layouts/AuthFrame'
import { useServerLine } from '../layouts/AuthLayout'
import { useReturnTo } from '../lib/returnTo'
import { ThisIsYou } from '../screens/welcome/ThisIsYou'
import { useSession } from '../stores/session'

/** A new account's first step. Once it is answered, or for anyone else, it leads on. */
export default function Welcome() {
    const user = useSession((s) => s.user)
    const returnTo = useReturnTo('/')
    const server = useServerLine()
    if (!user?.welcome) return <Navigate to={returnTo} replace />
    return (
        <AuthFrame {...server}>
            <ThisIsYou user={user} />
        </AuthFrame>
    )
}
