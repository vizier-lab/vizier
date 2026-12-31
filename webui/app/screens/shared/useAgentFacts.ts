import { useEffect, useState } from 'react'
import { getAgent } from '../../api/endpoints/agents'
import { getGrants, listIntegrations } from '../../api/endpoints/integrations'
import { NO_SELF_MANAGE, type SelfManage } from '../../lib/agentDraft'
import { savedFacts, type AgentFacts } from '../../lib/agentFacts'

/** How long what a saved agent can do is trusted before it is read again. */
const FRESH_MS = 30_000
const cache = new Map<string, { at: number; facts: AgentFacts }>()
const reading = new Map<string, Promise<AgentFacts>>()

/** Forgets an agent's cached abilities, after its settings are saved. */
export function forgetAgentFacts(agentId: string): void {
    cache.delete(agentId)
}

async function readFacts(agentId: string): Promise<AgentFacts> {
    const [detail, addons, grants] = await Promise.all([
        getAgent(agentId),
        listIntegrations(agentId, 'addon').catch(() => undefined),
        getGrants(agentId).catch(() => undefined),
    ])
    const selfManage: SelfManage = grants
        ? { addon: !!grants.grants.addon?.on, channel: !!grants.grants.channel?.on, mcp: !!grants.grants.mcp?.on }
        : { ...NO_SELF_MANAGE }
    return savedFacts(detail, addons?.items ?? [], selfManage)
}

/**
 * What a saved agent can do, for its portrait wherever it shows: its detail, its addons and its
 * grants, read once per agent while the page lives, again after a while or after a save.
 * Undefined until it is known.
 */
export function useAgentFacts(agentId: string | undefined): AgentFacts | undefined {
    const [known, setKnown] = useState<{ id: string; facts: AgentFacts }>()
    useEffect(() => {
        if (!agentId) return
        let alive = true
        const hit = cache.get(agentId)
        if (hit) setKnown({ id: agentId, facts: hit.facts })
        if (hit && Date.now() - hit.at < FRESH_MS) return
        let promise = reading.get(agentId)
        if (!promise) {
            promise = readFacts(agentId)
            reading.set(agentId, promise)
        }
        void promise.then(
            (facts) => {
                reading.delete(agentId)
                cache.set(agentId, { at: Date.now(), facts })
                if (alive) setKnown({ id: agentId, facts })
            },
            () => reading.delete(agentId)
        )
        return () => {
            alive = false
        }
    }, [agentId])
    return known && known.id === agentId ? known.facts : undefined
}
