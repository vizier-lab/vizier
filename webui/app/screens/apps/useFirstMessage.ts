import { useEffect } from 'react'
import { sideChannel } from '../../api/endpoints/chat'
import { appFirstMessage, type FirstMessage } from '../../stores/appFirstMessage'
import { draftKey, useDrafts } from '../../stores/chatDrafts'
import { topicKey, useConnection } from '../../stores/connection'
import { useSession } from '../../stores/session'
import { useTurns } from '../../stores/turns'

type Options = {
    appId: string
    agentId?: string
    topicId: string
    /** Whether the app's tools are offered to the conversation; `null` while that is being done. */
    offered: boolean | null
}

/**
 * Sends what a new app was asked to do once its conversation is connected and has the app's tools,
 * so the agent's first turn can build. What can't be sent is left in the message box.
 */
export function useFirstMessage({ appId, agentId, topicId, offered }: Options) {
    const userId = useSession((s) => s.user?.user_id)
    const connection = useConnection((s) => (agentId ? s.state[topicKey(agentId, topicId)] : undefined))

    const leave = (message: FirstMessage) => {
        if (!userId || !agentId) return
        useDrafts.getState().setText(draftKey(userId, agentId, sideChannel(appId), topicId), message.text)
    }

    useEffect(() => {
        if (!agentId || offered === null || (offered && connection !== 'open')) return
        const message = appFirstMessage.take(appId)
        if (!message) return
        const sent = offered && useTurns.getState().send(agentId, topicId, message.text, message.attachments, message.spoken)
        if (!sent) leave(message)
    }, [appId, agentId, topicId, offered, connection]) // eslint-disable-line react-hooks/exhaustive-deps

    // Left the app before it could go out: it waits in the box.
    useEffect(
        () => () => {
            const message = appFirstMessage.take(appId)
            if (message) leave(message)
        },
        [appId, agentId, topicId] // eslint-disable-line react-hooks/exhaustive-deps
    )
}
