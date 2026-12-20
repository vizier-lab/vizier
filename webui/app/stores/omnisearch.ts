import { create } from 'zustand'

type OmnisearchStore = {
    open: boolean
    setOpen: (open: boolean) => void
}

/** Whether search is open. The rail, the top bars and Ctrl K all reach it through here. */
export const useOmnisearch = create<OmnisearchStore>()((set) => ({
    open: false,
    setOpen: (open) => set({ open }),
}))
