import type { VizierAttachment } from '../api/frames'

/** What the person asked a new app to do, carried to its chat as the first message. */
export type FirstMessage = {
    appId: string
    text: string
    attachments: VizierAttachment[]
    spoken: boolean
}

// In memory only: a reload drops it, and nothing is sent twice.
let held: FirstMessage | undefined

export const appFirstMessage = {
    put(message: FirstMessage) {
        held = message
    },
    /** The message of this app, once: taking it clears it. */
    take(appId: string): FirstMessage | undefined {
        if (held?.appId !== appId) return undefined
        const message = held
        held = undefined
        return message
    },
}
