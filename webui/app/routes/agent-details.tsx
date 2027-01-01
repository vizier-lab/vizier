import { AgentDetailsList, AgentPortrait } from '@vizier/design'
import { Navigate, useParams } from 'react-router'
import { hiddenAgentPages } from '../lib/access'
import { detailsHref } from '../lib/agentDetails'
import { assetSrc } from '../lib/fileUrls'
import { useMobile } from '../lib/useMobile'
import { useAgentFacts } from '../screens/shared/useAgentFacts'
import { useModelNames } from '../lib/modelNames'
import { usePerson } from '../stores/people'
import { useAgents } from '../stores/agents'

/**
 * Everything about one agent, on a phone: reached from the button beside the agent in
 * the top bar or in the switcher. A wide screen has the agent column and its menu for this, so
 * there the address goes to the agent's config, its nearest page.
 */
export default function AgentDetails() {
    const { agentId = '' } = useParams()
    const mobile = useMobile()
    const { agents, health } = useAgents()
    const agent = agents.find((a) => a.agent_id === agentId)
    const model = health[agentId]?.model
    const names = useModelNames(model?.provider, model?.model)
    const facts = useAgentFacts(mobile ? agentId : undefined)

    const owner = usePerson(agent?.owner_id)

    if (!mobile) return <Navigate to={`/${agentId}/config`} replace />

    const hidden = hiddenAgentPages(agent)

    return (
        <div className="flex min-h-0 flex-1 flex-col overflow-y-auto">
            <div className="flex flex-col gap-24 px-16 pt-12 pb-24">
                <div className="flex justify-center">
                    <AgentPortrait
                        agentId={agentId}
                        name={agent?.name ?? agentId}
                        imageSrc={assetSrc(agent?.avatar_url)}
                        description={agent?.description?.trim() || undefined}
                        model={names.label}
                        owner={agent?.owner_username}
                        ownerName={owner?.name}
                        capabilities={facts?.capabilities}
                        managesAgents={facts?.managesAgents}
                    />
                </div>
                <AgentDetailsList hrefFor={(page) => detailsHref(agentId, page)} hiddenPages={hidden} />
            </div>
        </div>
    )
}
