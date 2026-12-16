import { useMemo } from 'react'
import { isUnreachable } from '../../lib/pwa/connectivity'
import { useConnection } from '../../stores/connection'
import { useConnectivity } from '../../stores/connectivity'
import { OfflineBanner } from './OfflineBanner'

/**
 * Says that the app has lost the engine, under the page's header; nothing while it has not. Each
 * header places it, since only the page knows where its header ends.
 */
export function ConnectionBanner({ className = 'pt-4' }: { className?: string }) {
    const offline = useConnectivity((s) => s.offline)
    const topicStates = useConnection((s) => s.state)
    const unreachable = useMemo(() => isUnreachable(offline, topicStates), [offline, topicStates])
    if (!unreachable) return null

    // Trying again re-reads the browser's answer and asks every lost socket to reconnect.
    const retry = () => {
        useConnectivity.getState().setOffline(!navigator.onLine)
        for (const [key, state] of Object.entries(topicStates)) {
            if (state !== 'offline') continue
            const cut = key.lastIndexOf('/')
            useConnection.getState().retry(key.slice(0, cut), key.slice(cut + 1))
        }
    }
    return (
        <div className={`px-16 pb-8 sm:px-24 ${className}`}>
            <OfflineBanner onRetry={retry} />
        </div>
    )
}
