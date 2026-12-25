import { useEffect, useState } from 'react'
import { listConversations, type ConversationPage } from '../api/endpoints/conversations'

/** How many conversations an agent has on each channel, of those the person may read. */
export function useConversationCounts(agentId: string) {
    const [counts, setCounts] = useState<ConversationPage['counts']>()
    const [failed, setFailed] = useState(false)
    useEffect(() => {
        const ctl = new AbortController()
        setCounts(undefined)
        setFailed(false)
        listConversations(agentId, { limit: 1 }, ctl.signal).then(
            (page) => !ctl.signal.aborted && setCounts(page.counts),
            () => !ctl.signal.aborted && setFailed(true)
        )
        return () => ctl.abort()
    }, [agentId])
    return { counts, failed }
}
