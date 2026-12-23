import { create } from 'zustand'

/** Counts changes made to the person's conversations (pinned, renamed, deleted), so every list of them looks again. */
export const useConversationList = create<{ version: number; changed: () => void }>()((set) => ({
    version: 0,
    changed: () => set((s) => ({ version: s.version + 1 })),
}))
