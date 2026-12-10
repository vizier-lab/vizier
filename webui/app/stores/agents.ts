import { create } from 'zustand'
import type { AgentProfile } from '@vizier/design'
import { agentsHealth, listAgents, updateProfile, type Agent, type AgentHealth, type SetupState } from '../api/endpoints/agents'
import { toast } from './toasts'
import { TERMINAL_MS, dropTerminal, isTerminal, onHelloSetups, onSetup, onSetupCleared } from '../lib/inboxFrames'
import { eta, setupProgress, type SetupSample } from '../lib/setupProgress'

// The setup helpers live in lib/ so frame handling can use them; importers keep this path.
export { eta, setupProgress, type SetupSample }

const HEALTH_MS = 10_000

/** The timer that drops each agent's finished setup, so a newer frame can cancel it. */
const terminalTimers = new Map<string, ReturnType<typeof setTimeout>>()

type Face = { profile: AgentProfile | null; avatar_url: string | null }

/** The last face the server confirmed for each agent with a save in flight. */
const lastSaved = new Map<string, Face>()
/** The newest save of each agent: a later one waits for it, and only the newest paints the result. */
const saves = new Map<string, Promise<boolean>>()

/** The face an agent has once `change` is applied to it. An empty profile is none at all. */
export function nextFace(agent: Pick<Agent, 'profile' | 'avatar_url'>, change: Partial<AgentProfile> & { avatarUrl?: string | null }): Face {
    const profile: AgentProfile = { ...agent.profile }
    for (const key of ['style', 'color', 'seed'] as const) {
        if (key in change) {
            const value = change[key]
            if (value === undefined || value === null) delete profile[key]
            else (profile as Record<string, unknown>)[key] = value
        }
    }
    return {
        profile: Object.keys(profile).length ? profile : null,
        avatar_url: 'avatarUrl' in change ? (change.avatarUrl ?? null) : (agent.avatar_url ?? null),
    }
}

function paint(set: (fn: (s: AgentStore) => Partial<AgentStore>) => void, agentId: string, profile: AgentProfile | null, avatar: string | null) {
    set((s) => ({
        agents: s.agents.map((a) => (a.agent_id === agentId ? { ...a, profile, avatar_url: avatar ?? undefined } : a)),
    }))
}

/** An agent whose creation is still running on the server: shown in the rail, busy, until it lands. */
export type CreatingAgent = { agentId: string; name: string }

type AgentStore = {
    agents: Agent[]
    /** Creations in flight, newest last. Cleared one at a time as each finishes. */
    creating: CreatingAgent[]
    health: Record<string, AgentHealth>
    setups: Record<string, SetupState>
    /** The last few progress samples per starting agent, for the ETA. */
    samples: Record<string, SetupSample[]>
    loaded: boolean
    refresh: () => Promise<void>
    refreshHealth: () => Promise<void>
    /** One agent's setup changed (an inbox `setup` frame). */
    applySetup: (state: SetupState) => void
    /** One agent's setup is gone (`setup_cleared`). */
    clearSetup: (agentId: string) => void
    /** A snapshot replaces every setup (`hello`). */
    replaceSetups: (list: SetupState[]) => void
    /** Forget every setup, e.g. on sign-out. */
    resetSetups: () => void
    /**
     * The owner changes an agent's face. It shows at once and is saved in the background; if the
     * server refuses, the face goes back to what was last saved and a toast says why. `seed: undefined`
     * is the pattern from the agent id, `avatarUrl: null` no picture.
     */
    setProfile: (agentId: string, change: Partial<AgentProfile> & { avatarUrl?: string | null }) => Promise<boolean>
    /** Show an agent that is being created, before the server has it. */
    startCreating: (agent: CreatingAgent) => void
    /** The creation finished, one way or another: drop the busy tile. */
    finishCreating: (agentId: string) => void
    /** Polls while the tab is visible; returns a stop function. */
    start: () => () => void
}

export const useAgents = create<AgentStore>()((set, get) => ({
    agents: [],
    creating: [],
    health: {},
    setups: {},
    samples: {},
    loaded: false,

    refresh: async () => {
        try {
            const agents = await listAgents()
            set({ agents: agents ?? [], loaded: true })
        } catch {
            set({ loaded: true })
        }
    },

    refreshHealth: async () => {
        try {
            const list = await agentsHealth()
            set({ health: Object.fromEntries((list ?? []).map((h) => [h.agent_id, h])) })
        } catch {
            /* keep the last known health */
        }
    },

    applySetup: (state) => {
        const before = get().setups[state.agent_id]?.phase
        set(onSetup(get(), state, Date.now()))
        watchTerminal(state)
        // The rail tile and the chat's "Starting" line read health, which is otherwise polled
        // every 10 s: follow the setup's phase changes at once instead.
        if (before !== state.phase) void followHealth(state)
        // An agent is stored once its build succeeds. After a reload no create call is waiting
        // to refresh the list, so the busy tile would vanish with no agent in its place.
        if (state.phase === 'ready' && !get().agents.some((a) => a.agent_id === state.agent_id)) {
            void awaitStored(state.agent_id)
        }
    },

    clearSetup: (agentId) => {
        cancelTerminal(agentId)
        set(onSetupCleared(get(), agentId))
    },

    replaceSetups: (list) => {
        terminalTimers.forEach((timer) => clearTimeout(timer))
        terminalTimers.clear()
        set(onHelloSetups(get(), list, Date.now()))
        list.forEach(watchTerminal)
    },

    resetSetups: () => {
        terminalTimers.forEach((timer) => clearTimeout(timer))
        terminalTimers.clear()
        set({ setups: {}, samples: {} })
    },

    setProfile: (agentId, change) => {
        const agent = get().agents.find((a) => a.agent_id === agentId)
        if (!agent) return Promise.resolve(false)
        // Each save carries the whole face, so two changes in quick succession must reach the server
        // in order, and a failure goes back to the last face the server confirmed.
        const confirmed = lastSaved.get(agentId) ?? { profile: agent.profile ?? null, avatar_url: agent.avatar_url ?? null }
        lastSaved.set(agentId, confirmed)
        const next = nextFace(agent, change)
        paint(set, agentId, next.profile, next.avatar_url)
        const run = (saves.get(agentId) ?? Promise.resolve()).then(async () => {
            try {
                const saved = await updateProfile(agentId, { ...next.profile, avatar_url: next.avatar_url })
                const face = { profile: saved?.profile ?? null, avatar_url: saved?.avatar_url ?? null }
                lastSaved.set(agentId, face)
                if (saves.get(agentId) === run) {
                    lastSaved.delete(agentId)
                    paint(set, agentId, face.profile, face.avatar_url)
                }
                return true
            } catch (e) {
                const back = lastSaved.get(agentId) ?? confirmed
                lastSaved.delete(agentId)
                paint(set, agentId, back.profile, back.avatar_url)
                toast.error('Couldn’t change the profile', e instanceof Error ? e.message : undefined)
                return false
            }
        })
        saves.set(agentId, run)
        return run
    },

    startCreating: (agent) =>
        set((s) => ({
            creating: [...s.creating.filter((c) => c.agentId !== agent.agentId), agent],
        })),

    finishCreating: (agentId) =>
        set((s) => ({ creating: s.creating.filter((c) => c.agentId !== agentId) })),

    start: () => {
        const { refresh, refreshHealth } = get()
        void refresh()
        void refreshHealth()
        const health = setInterval(() => {
            if (document.visibilityState === 'visible') void get().refreshHealth()
        }, HEALTH_MS)
        // Setup state is not polled: it arrives on the inbox stream (`stores/notifications.ts`
        // opens it), so a build that starts shows at once without a timer.
        return () => clearInterval(health)
    },
}))

/** `ready` is announced when the build ends, a moment before the agent is saved: re-read a few times. */
async function awaitStored(agentId: string) {
    for (let attempt = 0; attempt < 5; attempt++) {
        await useAgents.getState().refresh()
        if (useAgents.getState().agents.some((a) => a.agent_id === agentId)) return
        await new Promise((resolve) => setTimeout(resolve, 1000))
    }
}

/**
 * Re-read health after a setup changed phase. A finished build is announced just before the
 * supervisor marks the agent running, so a terminal phase re-reads until health leaves `starting`.
 */
async function followHealth(state: SetupState) {
    const attempts = isTerminal(state) ? 5 : 1
    for (let attempt = 0; attempt < attempts; attempt++) {
        if (attempt > 0) await new Promise((resolve) => setTimeout(resolve, 1000))
        await useAgents.getState().refreshHealth()
        if (useAgents.getState().health[state.agent_id]?.state !== 'starting') return
    }
}

function cancelTerminal(agentId: string) {
    const timer = terminalTimers.get(agentId)
    if (timer) clearTimeout(timer)
    terminalTimers.delete(agentId)
}

/**
 * A finished setup is dropped after a few seconds: the server prunes it only when it is next
 * read, so a client cannot wait to be told. A newer frame for the agent cancels the timer.
 */
function watchTerminal(state: SetupState) {
    cancelTerminal(state.agent_id)
    if (!isTerminal(state)) return
    terminalTimers.set(
        state.agent_id,
        setTimeout(() => {
            terminalTimers.delete(state.agent_id)
            const next = dropTerminal(useAgents.getState(), state)
            if (next) useAgents.setState(next)
        }, TERMINAL_MS)
    )
}
