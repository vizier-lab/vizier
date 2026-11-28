import { nanoid } from 'nanoid'
import { useCallback, useEffect } from 'react'
import { useNavigate, useParams, useSearchParams } from 'react-router'
import { CHANNEL, listTopics } from '../api/endpoints/chat'
import { removedApp } from '../lib/conversations'
import { lastTopic, rememberTopic } from '../lib/remember'
import { RemovedAppChat } from '../screens/apps/RemovedAppChat'
import { ChatView } from '../screens/chat/ChatView'
import { useSession } from '../stores/session'

/** An agent's chat, and a project session: the ordinary chat at its own address. */
export default function Chat() {
    const { agentId = '', topicId, projectId } = useParams()
    const navigate = useNavigate()
    const userId = useSession((s) => s.user?.user_id)
    // `?channel=app__<id>`: a conversation a removed app left with this agent (spec 071).
    const [search] = useSearchParams()
    const removed = projectId ? null : removedApp(search)

    // No topic in the URL: the one this person last had open, else the latest, else a fresh one.
    useEffect(() => {
        if (topicId) return
        let alive = true
        const remembered = userId ? lastTopic(userId, agentId) : null
        if (remembered) {
            navigate(`/${agentId}/chat/${remembered}`, { replace: true })
            return
        }
        listTopics(agentId, CHANNEL)
            .then((list) => {
                if (alive) navigate(`/${agentId}/chat/${list?.[0]?.topic_id ?? nanoid(10)}`, { replace: true })
            })
            .catch(() => {
                if (alive) navigate(`/${agentId}/chat/${nanoid(10)}`, { replace: true })
            })
        return () => {
            alive = false
        }
    }, [agentId, topicId === undefined]) // eslint-disable-line react-hooks/exhaustive-deps

    // The agent reopens on one of its own chats, never on a removed app's.
    useEffect(() => {
        if (userId && topicId && !removed) rememberTopic(userId, agentId, topicId)
    }, [userId, agentId, topicId, removed])

    const open = useCallback(
        (next: string) =>
            navigate(projectId ? `/${agentId}/projects/${projectId}/chat/${next}` : `/${agentId}/chat/${next}`),
        [agentId, projectId, navigate]
    )

    if (removed && topicId) return <RemovedAppChat agentId={agentId} appId={removed} topicId={topicId} />
    return <ChatView agentId={agentId} topicId={topicId} projectId={projectId} onNavigate={open} />
}
