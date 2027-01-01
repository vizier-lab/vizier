// `/connect#CODE`, the link the bots send. It stands outside the app shell: a
// signed-out person signs in and comes back here, and nothing is connected until they confirm.
import { Button, ConnectConfirm, connectConfirmTitle } from '@vizier/design'
import { useEffect, useState } from 'react'
import { Navigate, useLocation, useNavigate } from 'react-router'
import { transport } from '../api/transport'
import { AuthFrame, AuthHeading } from '../layouts/AuthFrame'
import { useServerLine } from '../layouts/AuthLayout'
import { builtChatPlatforms, clearStashedCode, codeFromHash, joinNames, platformName, stashCode, stashedCode } from '../lib/connect'
import { assetSrc } from '../lib/fileUrls'
import { useConnect } from '../screens/settings/useConnect'
import { useCapabilities } from '../stores/capabilities'
import { useSession } from '../stores/session'
import { toast } from '../stores/toasts'

const PROFILE = '/settings/profile'

/** The code the address carries, kept in this tab; else the one kept through a sign-in. */
function takeCode(hash: string): string | null {
    const fromLink = codeFromHash(hash)
    if (fromLink) stashCode(fromLink)
    return fromLink ?? stashedCode()
}

export default function Connect() {
    const location = useLocation()
    const navigate = useNavigate()
    const { token, user, load, signOut } = useSession()
    const built = builtChatPlatforms(useCapabilities((s) => s.features)).map(platformName)
    // The desktop app signs its owner in itself: there is no token and no signing out.
    const desktop = transport.authMode === 'desktop'
    // The app on a server is signed in by its shell: no token in the window there either.
    const signedIn = transport.authMode !== 'http' || !!token
    // Taken before anything can navigate away, so signing in doesn't lose it.
    const [code, setCode] = useState(() => takeCode(location.hash))

    useEffect(() => {
        if (signedIn && !user) void load()
    }, [signedIn]) // eslint-disable-line react-hooks/exhaustive-deps

    // Once it is kept, the code has no business staying in the address bar.
    useEffect(() => {
        if (!signedIn || !location.hash) return
        setCode(takeCode(location.hash))
        navigate(location.pathname, { replace: true })
    }, [signedIn, location.hash, location.pathname, navigate])

    const leave = () => {
        clearStashedCode()
        navigate(PROFILE, { replace: true })
    }

    const server = useServerLine()
    const flow = useConnect(user ? code : null, (result) => {
        toast.success(`${platformName(result.link.platform)} account connected`)
        leave()
    })

    if (!signedIn) return <Navigate to={`/login?returnTo=${encodeURIComponent('/connect')}`} replace />

    return (
        <AuthFrame {...server}>
            <div className="flex flex-col gap-16">
                {code ? (
                    <>
                        <AuthHeading title={connectConfirmTitle(flow)} />
                        <ConnectConfirm
                            {...flow}
                            person={user ? { userId: user.user_id, name: user.name ?? user.username, look: user.look, photoSrc: assetSrc(user.photo) } : undefined}
                            onCancel={leave}
                            // The code stays, so signing in as someone else comes back to it.
                            onSignOut={desktop ? undefined : signOut}
                        />
                    </>
                ) : (
                    <>
                        <AuthHeading title="No code to confirm">
                            Send /connect to an agent on {built.length > 0 ? joinNames(built, 'or') : 'a chat platform'}, then open its link or type the code on
                            your Profile.
                        </AuthHeading>
                        <div className="flex justify-center">
                            <Button onClick={leave}>Go to Profile</Button>
                        </div>
                    </>
                )}
            </div>
        </AuthFrame>
    )
}
