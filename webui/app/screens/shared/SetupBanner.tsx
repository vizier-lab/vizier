import { AgentName, Banner, ProgressBar } from '@vizier/design'
import type { SetupState } from '../../api/endpoints/agents'
import { setupLine, type SetupSample } from '../../lib/setupProgress'

type Props = {
    agentId: string
    agentName: string
    setup?: SetupState
    samples?: SetupSample[]
    /** It can't answer yet. Without it, an agent that already runs is fetching a model. */
    starting?: boolean
}

/** An agent getting ready, in one thin line. It goes away when the work ends, not before. */
export function SetupBanner({ agentId, agentName, setup, samples, starting }: Props) {
    const line = setupLine(setup, samples)
    return (
        <Banner
            tone="working"
            agentId={agentId}
            title={starting ? <>Starting <AgentName agentId={agentId}>{agentName}</AgentName></> : line.step}
            message={[starting && line.step, line.size].filter(Boolean).join(' · ') || undefined}
            meta={line.figures}
        >
            {line.downloading && <ProgressBar compact label={line.step} value={line.percent} />}
        </Banner>
    )
}
