import { create } from 'zustand'
import { transport, transportReady, type AgentAccess, type DesktopAgentAccess } from '../api/transport'

// What agents may do on this computer, as the app has it. One choice for every agent and account.
// Until the app has answered nothing counts as on, so no tool is offered that it would refuse.

type AgentAccessStore = AgentAccess & {
    ready: boolean
    /** Starts listening to the app; idempotent. */
    init: () => void
    /** Asks again: the level may be known by now. */
    refresh: () => Promise<void>
    /** Nothing moves before the app has answered. Fails when it could not be saved. */
    change: (change: Parameters<DesktopAgentAccess['set']>[0]) => Promise<void>
}

let started = false

export const useAgentAccess = create<AgentAccessStore>()((set) => {
    const take = ({ browser, companion, level }: AgentAccess) => set({ ready: true, browser, companion, level })
    return {
        ready: false,
        browser: false,
        companion: false,
        level: null,
        init: () => {
            if (started || typeof window === 'undefined') return
            started = true
            void transportReady.then(async () => {
                const app = transport.desktop?.agentAccess
                if (!app) return
                try {
                    await app.onChange(take)
                    take(await app.get())
                } catch (e) {
                    console.error('agent access could not be read', e)
                }
            })
        },
        refresh: async () => {
            const access = await transport.desktop?.agentAccess.get()
            if (access) take(access)
        },
        change: async (change) => {
            const access = await transport.desktop?.agentAccess.set(change)
            if (access) take(access)
        },
    }
})

/** The agents' own web browser may be used here. */
export const browserOn = () => useAgentAccess.getState().browser

/** Agents may ask to see the person's screen, and join them in the island. */
export const companionOn = () => useAgentAccess.getState().companion
