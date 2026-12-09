import { createContext } from 'react'

/** Opens a worker's or consultation's conversation from a row of the chat's trail. Absent where
 * the trail is only read (a shared snapshot, a task's run), and rows then show what they carry. */
export const OpenWork = createContext<{ open: (id: string) => void; title: (id: string) => string | undefined } | null>(null)
