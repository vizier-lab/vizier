import { nanoid } from 'nanoid'
import { useCallback, useEffect } from 'react'
import { useNavigate, useParams, useSearchParams } from 'react-router'
import { CHANNEL, listTopics } from '../api/endpoints/chat'
import { outsideApp } from '../lib/conversations'
import { lastTopic, rememberTopic } from '../lib/remember'
import { OutsideAppChat } from '../screens/apps/OutsideAppChat'
import { ChatView } from '../screens/chat/ChatView'
import { useSession } from '../stores/session'

/** An agent's chat, and a project session: the ordinary chat at its own address. */
export default function Chat() {
    const { agentId = '', topicId, projectId } = useParams()
    const navigate = useNavigate()
    const userId = useSession((s) => s.user?.user_id)
    // `?channel=app__<id>`: a conversation an app left with this agent (spec 071).
    const [search] = useSearchParams()
    const outside = projectId ? null : outsideApp(search)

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

    // The agent reopens on one of its own chats, never on an app's.
    useEffect(() => {
        if (userId && topicId && !outside) rememberTopic(userId, agentId, topicId)
    }, [userId, agentId, topicId, outside])

    const open = useCallback(
        (next: string) =>
            navigate(projectId ? `/${agentId}/projects/${projectId}/chat/${next}` : `/${agentId}/chat/${next}`),
        [agentId, projectId, navigate]
    )

    if (outside && topicId) return <OutsideAppChat agentId={agentId} appId={outside} topicId={topicId} />
    return <ChatView agentId={agentId} topicId={topicId} projectId={projectId} onNavigate={open} />
}
