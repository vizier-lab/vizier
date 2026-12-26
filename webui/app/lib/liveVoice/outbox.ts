/**
 * What a call's sentences go through on their way out: what the host does before any message, then
 * the parts of a message each one carries.
 */

import type { MessageParts } from '../messageExtras'
import { messageExtras } from '../messageExtras'

type Send = (frame: object) => boolean

export interface CallMessage {
    /** Runs when a sentence is finished. False drops the sentence: the agent never hears it. */
    before?(): Promise<boolean>
    /** What this sentence carries, read as it goes out. */
    parts(utteranceId: string): MessageParts
}

const START = 'live_voice_start'
const END = 'live_voice_utterance_end'
const STOP = 'live_voice_stop'

/**
 * `send` for a call. While a finished sentence waits for `before`, every later frame waits behind
 * it, so the next sentence can't overtake it. Hanging up waits for nothing.
 */
export function withMessage(send: Send, message: CallMessage): Send {
    let waiting: object[] | null = null
    let call = 0

    const sentence = (frame: object) => {
        const end = (frame as Record<string, { utterance_id: string }>)[END]
        return send({ [END]: { ...end, ...messageExtras(message.parts(end.utterance_id)) } })
    }

    const finish = async (frame: object, before: () => Promise<boolean>) => {
        const mine = call
        waiting = []
        const ok = await before().catch(() => false)
        // Hung up, or started again, in the meantime.
        if (mine !== call) return
        if (ok) sentence(frame)
        const held: object[] = waiting ?? []
        waiting = null
        for (const next of held) out(next)
    }

    const out: Send = (frame) => {
        if (STOP in frame || START in frame) {
            call += 1
            waiting = null
        }
        if (waiting) {
            waiting.push(frame)
            return true
        }
        if (END in frame) {
            if (!message.before) return sentence(frame)
            void finish(frame, () => message.before!())
            return true
        }
        return send(frame)
    }
    return out
}
