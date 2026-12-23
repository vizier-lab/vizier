// A conversation from when apps ran in the engine: the agent's ordinary chat now, on the
// channel it always had.

import { useCallback } from 'react'
import { useNavigate } from 'react-router'
import { appChannel } from '../../api/endpoints/apps'
import { ChatView } from '../chat/ChatView'

type Props = {
    agentId: string
    appId: string
    topicId: string
}

export function OutsideAppChat({ agentId, appId, topicId }: Props) {
    const navigate = useNavigate()
    // A new conversation is an ordinary one: nothing more is said on the old channel.
    const open = useCallback((next: string) => navigate(`/${agentId}/chat/${next}`), [agentId, navigate])
    return (
        <ChatView
            agentId={agentId}
            channel={appChannel(appId)}
            topicId={topicId}
            onNavigate={open}
            chrome={{ meta: 'webui · from an app', unshareable: true }}
        />
    )
}
