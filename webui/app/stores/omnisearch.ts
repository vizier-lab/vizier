import { create } from 'zustand'

/** What an agent is being chosen for. */
export type Picking = 'chat' | 'companion'

type OmnisearchStore = {
    open: boolean
    /** Search is asking for an agent rather than searching. */
    picking: Picking | null
    setOpen: (open: boolean) => void
    /** Opens it on the agents, to choose one. */
    pickAgent: (picking: Picking) => void
}

/** Whether search is open. The rail, the top bars and the shortcuts all reach it through here. */
export const useOmnisearch = create<OmnisearchStore>()((set) => ({
    open: false,
    picking: null,
    setOpen: (open) => set({ open, picking: null }),
    pickAgent: (picking) => set({ open: true, picking }),
}))
