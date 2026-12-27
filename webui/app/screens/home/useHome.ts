import { useEffect, useState } from 'react'
import {
    getRecent,
    getWaiting,
    type RecentConversation,
    type WaitingItem,
} from '../../api/endpoints/overview'
import { useAgents } from '../../stores/agents'
import { useNotifications } from '../../stores/notifications'

export type HomeData = {
    waiting?: WaitingItem[]
    recent?: RecentConversation[]
    /** Each list that could not be read; the other still shows. */
    failed: { waiting: boolean; recent: boolean }
}

/**
 * Home's two lists, each read on its own so one failing leaves the other. They are read again
 * when the inbox says listings may be stale (a question opened or closed, a new notification), when
 * an agent finishes setting up, and every 30 s while the page is visible.
 */
export function useHome(): HomeData {
    const [data, setData] = useState<HomeData>({ failed: { waiting: false, recent: false } })
    const stale = useNotifications((s) => s.staleTick)
    const arrived = useNotifications((s) => s.chats.length)
    const setups = useAgents((s) => Object.keys(s.setups).length)

    useEffect(() => {
        let alive = true
        const read = () => {
            getWaiting().then(
                (waiting) => alive && setData((d) => ({ ...d, waiting, failed: { ...d.failed, waiting: false } })),
                () => alive && setData((d) => ({ ...d, failed: { ...d.failed, waiting: true } }))
            )
            // More than Home names: they also say which agents were talked to last.
            getRecent(20).then(
                (recent) => alive && setData((d) => ({ ...d, recent, failed: { ...d.failed, recent: false } })),
                () => alive && setData((d) => ({ ...d, failed: { ...d.failed, recent: true } }))
            )
        }
        read()
        const id = setInterval(() => document.visibilityState === 'visible' && read(), 30_000)
        return () => {
            alive = false
            clearInterval(id)
        }
    }, [stale, arrived, setups])

    return data
}
