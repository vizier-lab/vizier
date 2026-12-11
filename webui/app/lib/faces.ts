import type { AgentProfile } from '@vizier/design'
import type { Agent } from '../api/endpoints/agents'

/**
 * The profile each sigil and agent name draws, by agent id. An agent with a picture is left out:
 * the picture stands in for the face, so it has no color to give its name. The profile it chose is
 * still stored, and comes back when the picture is removed.
 */
export function faceProfiles(agents: Pick<Agent, 'agent_id' | 'profile' | 'avatar_url'>[]): Map<string, AgentProfile> {
    return new Map(agents.flatMap((a) => (a.profile && !a.avatar_url ? [[a.agent_id, a.profile] as const] : [])))
}
