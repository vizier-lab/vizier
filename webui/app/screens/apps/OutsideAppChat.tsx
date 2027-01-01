// An app's conversation opened away from its app (a search result, or one from when apps ran
// in the engine): the ordinary chat, on the channel it was held on, without the app's tools.

import { useCallback } from 'react'
import { useNavigate } from 'react-router'
import { ChatView, type ChatChrome } from '../chat/ChatView'

type Props = {
    agentId: string
    channel: string
    topicId: string
    /** Where it comes from, in the header. */
    meta?: string
    /** What can be asked for by name there, and the engine does not know. */
    skills?: ChatChrome['skills']
}

export function OutsideAppChat({ agentId, channel, topicId, meta = 'webui · from an app', skills }: Props) {
    const navigate = useNavigate()
    // A new conversation is an ordinary one: only the app starts chats on its own channel.
    const open = useCallback((next: string) => navigate(`/${agentId}/chat/${next}`), [agentId, navigate])
    return (
        <ChatView
            agentId={agentId}
            channel={channel}
            topicId={topicId}
            onNavigate={open}
            chrome={{ meta, unshareable: true, skills }}
        />
    )
}
