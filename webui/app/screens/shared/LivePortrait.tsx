import { AgentPortrait } from '@vizier/design'
import { assetSrc } from '../../lib/fileUrls'
import { useModelNames } from '../../lib/modelNames'
import { usePerson } from '../../stores/people'
import { useAgents } from '../../stores/agents'
import { useAgentFacts } from './useAgentFacts'

/** An agent's portrait from what the app already knows of it, kept current while it shows. */
export function LivePortrait({ agentId }: { agentId: string }) {
    const agent = useAgents((s) => s.agents.find((a) => a.agent_id === agentId))
    const model = useAgents((s) => s.health[agentId]?.model)
    const facts = useAgentFacts(agentId)
    const names = useModelNames(model?.provider, model?.model)
    const owner = usePerson(agent?.owner_id)
    if (!agent) return null
    return (
        <AgentPortrait
            agentId={agentId}
            name={agent.name}
            imageSrc={assetSrc(agent.avatar_url)}
            description={agent.description?.trim() || undefined}
            model={names.label}
            owner={agent.owner_username}
            ownerName={owner?.name}
            capabilities={facts?.capabilities}
            managesAgents={facts?.managesAgents}
        />
    )
}
