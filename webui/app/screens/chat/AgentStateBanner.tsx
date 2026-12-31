import { AgentName, Banner, Button } from '@vizier/design'
import type { AgentHealth } from '../../api/endpoints/agents'
import type { ConnectionState } from '../../api/socket'
import { setupLine, type SetupSample } from '../../lib/setupProgress'
import type { SetupState } from '../../api/endpoints/agents'
import { useConnectivity } from '../../stores/connectivity'
import { relativeTime } from '../../lib/format'
import { SetupBanner } from '../shared/SetupBanner'

type Props = {
    agentName: string
    agentId: string
    health?: AgentHealth
    setup?: SetupState
    samples?: SetupSample[]
    connection: ConnectionState
    /** The connection came back a moment ago. */
    reconnected?: boolean
    onRetryNow: () => void
    configHref: string
}

/**
 * Why the agent can't answer right now, or that the connection dropped for a moment. One that
 * stays lost is the app's own banner (`OfflineBanner`), which also reconnects this conversation.
 */
export function AgentStateBanner({ agentName, agentId, health, setup, samples, connection, reconnected, onRetryNow, configHref }: Props) {
    const offline = useConnectivity((s) => s.offline)
    const lines = []

    // An agent that already runs says it too, while it fetches a model.
    const starting = health?.state === 'starting'
    if (starting || (health?.state !== 'failed' && setupLine(setup, samples).downloading)) {
        lines.push(<SetupBanner key="setup" agentId={agentId} agentName={agentName} setup={setup} samples={samples} starting={starting} />)
    } else if (health?.state === 'failed') {
        lines.push(
            <Banner
                key="failed"
                tone="failed"
                title={
                    <>
                        <AgentName agentId={agentId}>{agentName}</AgentName>
                        {` couldn't start${health.failures > 1 ? ` · ${health.failures} failures` : ''}${health.next_retry_at ? ` · retry ${relativeTime(health.next_retry_at)}` : ''}`}
                    </>
                }
                message={health.last_error}
                actions={
                    <>
                        <Button size="sm" variant="secondary" onClick={onRetryNow}>
                            Retry now
                        </Button>
                        <Button size="sm" variant="ghost" onClick={() => location.assign(configHref)}>
                            Open config
                        </Button>
                    </>
                }
            />
        )
    }

    if (reconnected && connection === 'open') {
        lines.push(<Banner key="conn" tone="reconnected" title="Back online" />)
    } else if (connection === 'reconnecting' && !offline) {
        lines.push(<Banner key="conn" tone="offline" title="Connection lost · reconnecting…" />)
    }

    return lines.length ? <div className="flex flex-col gap-8 px-16 py-8 sm:px-24">{lines}</div> : null
}
