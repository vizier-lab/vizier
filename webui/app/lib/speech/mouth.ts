/**
 * Speaking a call's replies on this computer.
 *
 * The server sends a reply as segments of text. They are spoken in order, the next one made while
 * the last one plays, and what was heard is kept as the reply's recording.
 */

import { joinPcm16, pcm16ToFloat, SAMPLE_RATE, type SayFrame } from '../liveVoice/frames'
import type { Player } from '../liveVoice/player'

/** Why the voice stopped for the rest of the call. */
export type VoiceTrouble = 'failed' | 'slow'

/** Speech is made this far ahead of what is heard. More would be wasted when the person interrupts. */
const AHEAD_MS = 12_000
/** This much speech is measured before the computer is called too slow. */
const JUDGED_MS = 3_000
/** Less than this was not heard as speech. */
const KEPT_MS = 200

export interface MouthDeps {
    say(text: string): Promise<Int16Array>
    player: Pick<Player, 'enqueue' | 'stop'>
    now(): number
    /** The first sound of a reply is on its way, or the reply is over. */
    onSpeaking(speaking: boolean, audibleInMs: number): void
    /** What was heard of a message. */
    onHeard(historyUid: string, samples: Int16Array): void
    onTrouble(trouble: VoiceTrouble): void
}

type Reply = {
    generation: number
    uid?: string
    queue: SayFrame[]
    played: { samples: Int16Array; startsAt: number }[]
    /** Its last segment is queued in the player. */
    said: boolean
    timer?: ReturnType<typeof setTimeout>
}

const msOf = (samples: Int16Array) => (samples.length / SAMPLE_RATE) * 1000

export class Mouth {
    private reply: Reply | null = null
    private making = false
    /** How long speech took to make, and how long it is. The call's first segment is left out: it may load the model. */
    private made = { segments: 0, tookMs: 0, soundMs: 0 }

    constructor(private readonly deps: MouthDeps) {}

    /** A reply is being read aloud, or about to be. */
    get speaking(): boolean {
        return this.reply !== null
    }

    get generation(): number {
        return this.reply?.generation ?? -1
    }

    add(frame: SayFrame): void {
        if (this.reply && this.reply.generation !== frame.generation) this.stop()
        const reply = (this.reply ??= {
            generation: frame.generation,
            uid: frame.history_uid,
            queue: [],
            played: [],
            said: false,
        })
        reply.queue.push(frame)
        void this.work()
    }

    /** Silence, now. What was heard so far is still kept. */
    stop(): void {
        const reply = this.reply
        if (!reply) return
        this.reply = null
        clearTimeout(reply.timer)
        this.deps.player.stop()
        this.keep(reply)
        this.deps.onSpeaking(false, 0)
    }

    private endsAt(reply: Reply): number {
        const last = reply.played[reply.played.length - 1]
        return last ? last.startsAt + msOf(last.samples) : this.deps.now()
    }

    private async work(): Promise<void> {
        if (this.making) return
        this.making = true
        try {
            for (let reply = this.reply; reply && !reply.said && reply.queue.length > 0; reply = this.reply) {
                const ahead = this.endsAt(reply) - this.deps.now() - AHEAD_MS
                if (ahead > 0) {
                    clearTimeout(reply.timer)
                    reply.timer = setTimeout(() => void this.work(), ahead)
                    return
                }
                await this.sayNext(reply, reply.queue.shift()!)
            }
        } finally {
            this.making = false
        }
    }

    private async sayNext(reply: Reply, frame: SayFrame): Promise<void> {
        const startedAt = this.deps.now()
        const samples = frame.text.trim() ? await this.deps.say(frame.text).catch(() => null) : new Int16Array()
        // Interrupted meanwhile.
        if (this.reply !== reply) return
        if (!samples) return this.giveUp(reply, 'failed')
        if (samples.length > 0) {
            const { audibleInMs } = this.deps.player.enqueue(pcm16ToFloat(samples), SAMPLE_RATE, frame.final)
            reply.played.push({ samples, startsAt: this.deps.now() + audibleInMs })
            if (reply.played.length === 1) this.deps.onSpeaking(true, audibleInMs)
            if (this.made.segments++ > 0) {
                this.made.tookMs += this.deps.now() - startedAt
                this.made.soundMs += msOf(samples)
            }
        }
        const { tookMs, soundMs } = this.made
        if (soundMs >= JUDGED_MS && tookMs > soundMs) this.giveUp(reply, 'slow')
        else if (frame.final) this.finish(reply)
    }

    /** What is in the player plays on; nothing follows it. */
    private giveUp(reply: Reply, trouble: VoiceTrouble): void {
        reply.queue = []
        this.finish(reply)
        this.deps.onTrouble(trouble)
    }

    private finish(reply: Reply): void {
        reply.said = true
        reply.timer = setTimeout(
            () => {
                if (this.reply !== reply) return
                this.reply = null
                this.keep(reply)
                this.deps.onSpeaking(false, 0)
            },
            Math.max(0, this.endsAt(reply) - this.deps.now())
        )
    }

    private keep({ uid, played }: Reply): void {
        const now = this.deps.now()
        const heard = played.map(({ samples, startsAt }) => samples.subarray(0, Math.max(0, Math.round(((now - startsAt) * SAMPLE_RATE) / 1000))))
        const samples = joinPcm16(heard)
        if (uid && msOf(samples) >= KEPT_MS) this.deps.onHeard(uid, samples)
    }
}
