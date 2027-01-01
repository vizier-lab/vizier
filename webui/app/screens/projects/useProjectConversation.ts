import { useEffect, useState } from 'react'
import { offerProjectTools } from '../../lib/clientTools/project'
import { projectChannel, type Scope } from '../../lib/projects'
import { projectHost, useProjects } from '../../stores/projects'
import { toast } from '../../stores/toasts'
import { useTurns } from '../../stores/turns'

/**
 * Opens a project's conversation with its folder and its tools, and says once a message can be sent.
 * The page opens and closes the conversation itself, not the chat inside it, whose cleanup runs after
 * this one: a turn left running keeps its tools only when the conversation closes before they go.
 */
export function useProjectConversation(scope: Scope, branch?: string): boolean {
    const { agentId, projectId, topicId } = scope
    const [ready, setReady] = useState<string | null>(null)

    useEffect(() => {
        void useTurns.getState().open(agentId, topicId, projectChannel(projectId))
        return () => useTurns.getState().close(agentId, topicId)
    }, [agentId, projectId, topicId])

    // It has a place to work before anything is said in it.
    useEffect(() => {
        let alive = true
        let stop = () => {}
        projectHost()
            .then((host) => host.startSession(scope.projectId, scope.topicId, branch))
            .then(
                () => {
                    if (!alive) return
                    const unwatch = useProjects.getState().watch(scope)
                    const tools = offerProjectTools(scope)
                    stop = () => {
                        unwatch()
                        tools.stop()
                    }
                    // The first message already comes with the project's tools.
                    void tools.offered.then(() => alive && setReady(scope.topicId))
                },
                (e: unknown) => alive && toast.error("Couldn't open the conversation in this project", e instanceof Error ? e.message : undefined)
            )
        return () => {
            alive = false
            stop()
        }
    }, [scope, branch])

    return ready === topicId
}
