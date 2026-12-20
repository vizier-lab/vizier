import type { Agent, AgentHealth } from '../../api/endpoints/agents'
import { agentState } from '../../api/endpoints/agents'
import { sidebarTime } from '../../lib/conversations'
import { matchesAll } from './match'
import { lastUsed, type RecentPlace } from './recent'

export type AgentHit = {
    agent: Agent
    /** "here", "working" (with a live dot) or when it was last used. */
    fact?: string
    working: boolean
}

/** The agents as the search lists them, in name order; `words` narrows by name, id and description. */
export function agentHits(
    agents: Agent[],
    options: { words: string[]; current?: string; health: Record<string, AgentHealth>; recent: RecentPlace[]; now?: Date }
): AgentHit[] {
    const { words, current, health, recent, now } = options
    return agents
        .filter((a) => matchesAll(words, a.name, a.agent_id, a.description))
        .sort((a, b) => a.name.localeCompare(b.name))
        .map((agent) => {
            const working = agent.agent_id !== current && agentState(health[agent.agent_id]) === 'running'
            const used = lastUsed(recent, agent.agent_id)
            const fact = agent.agent_id === current ? 'here' : working ? 'working' : used ? sidebarTime(used, now) : undefined
            return { agent, fact, working }
        })
}
