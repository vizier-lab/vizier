/**
 * Listening on this computer during a call.
 *
 * The call's audio still goes to the server, which keeps the recording. The ear keeps a copy of
 * each sentence, has it transcribed here once the sentence is over, and sends the words.
 */

import { joinPcm16, SAMPLE_RATE, pcm16ToFloat, utteranceTextFrame } from '../liveVoice/frames'
import { encodeWav } from '../wavRecorder'

type Sentence = { id: string; chunks: Int16Array[] }

export interface EarDeps {
    transcribe(recording: Blob): Promise<string>
    /** False when the connection is down: the words wait for it. */
    send(frame: object): boolean
}

export class Ear {
    private open: Sentence | null = null
    private over: Sentence[] = []
    private unsent: object[] = []
    private working = false

    constructor(private readonly deps: EarDeps) {}

    /** A sentence begins. One still open had no end, so nobody waits for its words. */
    start(id: string): void {
        this.open = { id, chunks: [] }
    }

    chunk(samples: Int16Array): void {
        this.open?.chunks.push(samples)
    }

    /** The sentence that is open was a knock or a cough. */
    drop(): void {
        this.open = null
    }

    /**
     * The sentence is over: the person paused, or the server closed it at its length limit, which
     * it says by keeping a recording the page never ended.
     */
    end(id: string): void {
        if (this.open?.id !== id) return
        this.over.push(this.open)
        this.open = null
        void this.work()
    }

    /** The server didn't take the sentence, so its words are not wanted. */
    forget(id: string): void {
        this.over = this.over.filter((sentence) => sentence.id !== id)
    }

    /** The connection is back. */
    flush(): void {
        const waiting = this.unsent.splice(0)
        for (const frame of waiting) this.send(frame)
    }

    /** One at a time and in order: two at once would only slow each other down. */
    private async work(): Promise<void> {
        if (this.working) return
        this.working = true
        for (let next = this.over.shift(); next; next = this.over.shift()) {
            const recording = encodeWav(pcm16ToFloat(joinPcm16(next.chunks)), SAMPLE_RATE)
            const words = await this.deps.transcribe(recording).then(
                (text) => text.trim(),
                () => null
            )
            this.send(utteranceTextFrame(next.id, words))
        }
        this.working = false
    }

    private send(frame: object): void {
        if (!this.deps.send(frame)) this.unsent.push(frame)
    }
}
