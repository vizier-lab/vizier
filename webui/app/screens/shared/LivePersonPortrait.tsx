import { PersonPortrait } from '@vizier/design'
import { useEffect, useState } from 'react'
import { getPersonCard, type PersonCard } from '../../api/endpoints/people'
import { assetSrc } from '../../lib/fileUrls'
import { usePeople, usePerson } from '../../stores/people'

/** How long the agents two people share are trusted before they are read again. */
const FRESH_MS = 60_000
type Agents = PersonCard['agents']
const cache = new Map<string, { at: number; of: string; agents: Agents }>()

/** The agents you and this person may both use. */
function useSharedAgents(userId: string): Agents | undefined {
    // Whoever they are to you, a change to them or a gap in the stream makes the answer old.
    const of = usePeople((s) => `${s.changes[''] ?? 0}.${s.changes[userId] ?? 0}`)
    const [, arrived] = useState(0)
    useEffect(() => {
        const held = cache.get(userId)
        if (held && held.of === of && Date.now() - held.at < FRESH_MS) return
        let alive = true
        getPersonCard(userId).then(
            ({ agents }) => {
                cache.set(userId, { at: Date.now(), of, agents })
                if (alive) arrived((n) => n + 1)
            },
            // The card is whole without them.
            () => {}
        )
        return () => {
            alive = false
        }
    }, [userId, of])
    return cache.get(userId)?.agents
}

/** A person's card: who they are at once, and the agents you share when they arrive. */
export function LivePersonPortrait({ userId }: { userId: string }) {
    const person = usePerson(userId)
    const agents = useSharedAgents(userId)
    if (!person) return null
    return (
        <PersonPortrait
            userId={userId}
            name={person.name}
            username={person.username}
            role={person.role_name}
            bio={person.bio ?? undefined}
            look={person.look}
            photoSrc={assetSrc(person.photo)}
            agents={agents?.recent.map((a) => ({ id: a.agent_id, name: a.name, imageSrc: assetSrc(a.avatar_url) }))}
            agentCount={agents?.total}
        />
    )
}
