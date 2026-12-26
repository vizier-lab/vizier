import { useEffect, useState } from 'react'
import { api } from '../../api/client'
import { useAgentAllows } from '../../lib/access'
import { skillDescription } from '../../lib/skillDescription'

type Skill = { name: string; description: string }
const NONE: Skill[] = []

/** The skills an agent can be asked to use, its own first, each described in one line. */
export function useAgentSkills(agentId: string | undefined): Skill[] {
    const [found, setFound] = useState<{ agentId: string; skills: Skill[] } | null>(null)
    // The agent's own skills are part of its memory: someone shared only Chat is not asked them.
    const readsSkills = useAgentAllows(agentId ?? '', 'read_memory')
    useEffect(() => {
        if (!agentId) return
        let alive = true
        const mine = readsSkills ? api.get<Skill[]>(`/agents/${agentId}/skills`) : Promise.resolve([])
        void Promise.allSettled([mine, api.get<Skill[]>('/skills')]).then((read) => {
            if (!alive) return
            const list = read.flatMap((r) => (r.status === 'fulfilled' ? (r.value ?? []) : []))
            const seen = new Set<string>()
            const skills = list
                // The agent's own copy wins a slug, exactly as `use_skill` resolves it.
                .filter((s) => (seen.has(s.name) ? false : (seen.add(s.name), true)))
                // A catalogue paragraph, drawn on one line beside the name.
                .map((s) => ({ name: s.name, description: skillDescription(s.description) }))
            setFound({ agentId, skills })
        })
        return () => {
            alive = false
        }
    }, [agentId, readsSkills])
    return found && found.agentId === agentId ? found.skills : NONE
}
