import { useMemo } from 'react'
import { useParams } from 'react-router'
import { agentSecrets } from '../api/endpoints/secrets'
import { SecretList } from '../screens/secrets/SecretList'
import { useAgents } from '../stores/agents'

/** An agent's own secrets, for its scripts and its connections. */
export default function Secrets() {
    const { agentId = '' } = useParams()
    const store = useMemo(() => agentSecrets(agentId), [agentId])
    const agentName = useAgents((s) => s.agents.find((a) => a.agent_id === agentId)?.name) ?? agentId
    return (
        <SecretList
            key={agentId}
            store={store}
            title="Secrets"
            refused={{ title: 'You can’t manage this agent’s secrets', message: 'Only its owner can, with a role that includes agent secrets.' }}
            empty="Store a credential this agent needs. Its connections and scripts can use it; neither you nor the model can see it again."
            note={`${agentName} can use these in a script, and its connections can refer to them, without anyone seeing them.`}
            replacing="Scripts and connections use the new value from the next turn. A running turn is not interrupted."
            unused="No connection uses it. A script that asks for it is told there is none."
        />
    )
}
