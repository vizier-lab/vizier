import { useCallback } from 'react'
import { artifactActivity } from '../../api/endpoints/artifacts'
import { ChangeLog } from '../shared/ChangeLog'

/** The artifact store's change record: who promoted, replaced or deleted which file. */
export function ArtifactActivity({ agentId }: { agentId: string }) {
    const load = useCallback(
        async (cursor?: string) => {
            const page = await artifactActivity(agentId, cursor, 20)
            return {
                next: page.next,
                items: page.items.map((e) => ({ id: e.id, actor: e.actor_name, at: e.created_at, text: <>{e.action} <span className="type-code">{e.artifact_name}</span></> })),
            }
        },
        [agentId]
    )
    return <ChangeLog load={load} empty="Nothing has changed yet. Every promotion, replacement and deletion is recorded here, with who made it." />
}
