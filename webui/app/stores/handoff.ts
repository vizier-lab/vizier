import type { VizierAttachment } from '../api/frames'

/** A first message typed on Home, carried to the new chat that sends it. */
export type Handoff = {
    agentId: string
    topicId: string
    text: string
    attachments: VizierAttachment[]
    spoken: boolean
}

// In memory only: a reload drops it, and the chat then opens empty with nothing sent twice.
let held: Handoff | undefined

export const handoff = {
    put(h: Handoff) {
        held = h
    },
    /** The message for this chat, once: taking it clears it. */
    take(agentId: string, topicId: string): Handoff | undefined {
        if (!held || held.agentId !== agentId || held.topicId !== topicId) return undefined
        const h = held
        held = undefined
        return h
    },
}
