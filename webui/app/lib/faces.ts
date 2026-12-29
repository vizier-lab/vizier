import type { AgentProfile } from '@vizier/design'
import type { Agent } from '../api/endpoints/agents'

/**
 * The profile each sigil and agent name draws, by agent id. An agent with a picture is in it too:
 * the picture only stands in for the pattern, and the color its owner chose still marks its name and
 * its work in the chat.
 */
export function faceProfiles(agents: Pick<Agent, 'agent_id' | 'profile'>[]): Map<string, AgentProfile> {
    return new Map(agents.flatMap((a) => (a.profile ? [[a.agent_id, a.profile] as const] : [])))
}
