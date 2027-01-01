import { useContext } from 'react'
import { scopeKey, type ProjectSpec } from '../../lib/projects'
import { projectHost } from '../../stores/projects'
import { toast } from '../../stores/toasts'
import { useTurns } from '../../stores/turns'
import { ReferringContext } from '../shared/references'
import { useRead, useWorkspace } from './workspace'

/** A spec with everything known about it, read again whenever the folder changes. */
export function useSpec(path: string | null) {
    const { scope, workspace } = useWorkspace()
    return useRead<ProjectSpec | null>(`${scopeKey(scope)}:spec:${path}`, workspace.version, async () => (path ? (await projectHost()).spec(scope, path) : null))
}

/** Does something with the host, and says so when it could not. */
export async function attempt(what: string, work: () => Promise<void>): Promise<boolean> {
    try {
        await work()
        return true
    } catch (e) {
        toast.error(what, e instanceof Error ? e.message : undefined)
        return false
    }
}

/** Sends the agent a message from beside the chat. */
export function useTellAgent() {
    const { scope } = useWorkspace()
    return (text: string) => {
        const sent = useTurns.getState().send(scope.agentId, scope.topicId, text)
        if (!sent) toast.error('Not sent', 'The agent can’t be reached right now.')
        return sent
    }
}

/** Puts a passage above the person's own words in the message box; undefined where they can't write. */
export function useQuote() {
    const referring = useContext(ReferringContext)
    return referring && ((path: string, text: string) => referring.refer({ kind: 'artifact', path, text }))
}
