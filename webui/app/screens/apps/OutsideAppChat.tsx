// An app's conversation opened away from its app (a search result, or one from when apps ran
// in the engine): the ordinary chat, on the channel it was held on, without the app's tools.

import { useCallback } from 'react'
import { useNavigate } from 'react-router'
import { ChatView } from '../chat/ChatView'

type Props = {
    agentId: string
    channel: string
    topicId: string
}

export function OutsideAppChat({ agentId, channel, topicId }: Props) {
    const navigate = useNavigate()
    // A new conversation is an ordinary one: only the app starts chats on its own channel.
    const open = useCallback((next: string) => navigate(`/${agentId}/chat/${next}`), [agentId, navigate])
    return (
        <ChatView
            agentId={agentId}
            channel={channel}
            topicId={topicId}
            onNavigate={open}
            chrome={{ meta: 'webui · from an app', unshareable: true }}
        />
    )
}
