import { create } from 'zustand'
import { transport, transportReady, type CompanionStatus, type DesktopCompanion } from '../api/transport'
import { errorText } from '../lib/desktop'
import { isInIsland } from '../lib/companion'
import { toast } from './toasts'

/** The path of the island's own page: it is a second window with the same app in it. */
export const ISLAND_PATH = '/companion'

/** This page is the island. Its window never goes anywhere else. */
export const isIsland = typeof window !== 'undefined' && window.location.pathname === ISLAND_PATH

type CompanionStore = {
    /** Companion mode as the shell has it; null outside the desktop app and before it answered. */
    status: CompanionStatus | null
    /** Starts listening to the shell; idempotent. */
    init: () => void
    /** Opens the island on a conversation, or brings it to the front there. */
    open: (agentId: string, topicId: string) => Promise<void>
    /** Opens the island on a conversation, or ends companion mode where it is open already. */
    toggle: (agentId: string, topicId: string) => Promise<void>
}

let started = false

async function attempt(what: (companion: DesktopCompanion) => Promise<void>) {
    const companion = transport.desktop?.companion
    if (!companion) return
    try {
        await what(companion)
    } catch (e) {
        toast.error('Companion mode didn’t open', errorText(e, 'Something went wrong.'))
    }
}

export const useCompanion = create<CompanionStore>()((set, get) => ({
    status: null,
    init: () => {
        if (started || typeof window === 'undefined') return
        started = true
        void transportReady.then(async () => {
            const companion = transport.desktop?.companion
            if (!companion) return
            try {
                await companion.onChange((status) => set({ status }))
                set({ status: await companion.status() })
            } catch {
                /* an older shell without companion mode */
            }
        })
    },
    open: (agentId, topicId) => attempt((companion) => companion.open({ agent_id: agentId, topic_id: topicId })),
    toggle: (agentId, topicId) =>
        isInIsland(get().status, agentId, topicId) ? attempt((companion) => companion.end()) : get().open(agentId, topicId),
}))

/** The page of the conversation in the island, which the person reads there. */
export function islandChat(): string | null {
    const status = useCompanion.getState().status
    return status?.open ? `/${status.agent_id}/chat/${status.topic_id}` : null
}
