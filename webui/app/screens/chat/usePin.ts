import { useEffect, useState } from 'react'
import { listConversations, pinConversation } from '../../api/endpoints/conversations'
import { useConversationList } from '../../stores/conversationList'
import { toast } from '../../stores/toasts'

/** Whether the agent's WebUI conversation is pinned, and pinning it. Without a topic it asks nothing. */
export function usePin(agentId: string, topicId: string | undefined) {
    const version = useConversationList((s) => s.version)
    const [pinned, setPinned] = useState(false)
    useEffect(() => {
        if (!topicId) return
        const ctl = new AbortController()
        listConversations(agentId, { channel: 'webui', pinned: true, limit: 100 }, ctl.signal).then(
            (page) => !ctl.signal.aborted && setPinned(page.items.some((c) => c.latest_topic === topicId)),
            () => {
                /* it reads as not pinned */
            }
        )
        return () => ctl.abort()
    }, [agentId, topicId, version])

    const toggle = async () => {
        if (!topicId) return
        try {
            // All of the person's WebUI conversations with an agent share one channel.
            const channel = (await listConversations(agentId, { channel: 'webui', limit: 1 })).items[0]?.channel
            if (!channel) return
            await pinConversation(agentId, { channel, latest_topic: topicId }, !pinned)
            toast.success(pinned ? 'Unpinned' : 'Pinned')
            useConversationList.getState().changed()
        } catch (e) {
            toast.error(pinned ? "Couldn't unpin the conversation" : "Couldn't pin the conversation", e instanceof Error ? e.message : undefined)
        }
    }
    return { pinned, toggle }
}
