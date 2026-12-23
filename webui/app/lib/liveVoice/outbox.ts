/**
 * A call whose sentences are ordinary messages of this client: each goes out with the client's
 * tools and notes, after what the host does before any message.
 */

type Send = (frame: object) => boolean

export interface CallClient {
    /** Runs when a sentence is finished. False drops the sentence: the agent never hears it. */
    before(): Promise<boolean>
    /** This client's tools and notes, read when the frame goes out. */
    extras(): object
}

const START = 'live_voice_start'
const END = 'live_voice_utterance_end'
const STOP = 'live_voice_stop'

/**
 * `send` for such a call. While a finished sentence waits for `before`, every later frame waits
 * behind it, so the next sentence can't overtake it. Hanging up waits for nothing.
 */
export function withClient(send: Send, client: CallClient): Send {
    let waiting: object[] | null = null
    let call = 0

    const carrying = (frame: object) => {
        const key = START in frame ? START : END in frame ? END : null
        return key ? { [key]: { ...(frame as Record<string, object>)[key], ...client.extras() } } : frame
    }

    const finish = async (frame: object) => {
        const mine = call
        waiting = []
        const ok = await client.before().catch(() => false)
        // Hung up, or started again, in the meantime.
        if (mine !== call) return
        if (ok) send(carrying(frame))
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
            void finish(frame)
            return true
        }
        return send(carrying(frame))
    }
    return out
}
