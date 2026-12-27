import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { SilentPlayer } from './player'
import { LiveVoiceClient, type DeviceSpeech } from './session'

beforeEach(() => void vi.useFakeTimers({ now: 1000 }))
afterEach(() => void vi.useRealTimers())

/** A call on a computer that listens, and speaks as long as `voice` is there. */
async function call(device: DeviceSpeech) {
    const sent: Record<string, any>[] = []
    const told: Record<string, any>[] = []
    const spoken: [string, number][] = []
    let mic!: { onChunk(samples: Int16Array): void; onWindow(samples: Float32Array): void }
    const here = { ...device }
    const client = new LiveVoiceClient({
        send: (frame) => !!sent.push(frame),
        tell: (frame) => !!told.push(frame),
        player: new SilentPlayer(),
        openCapture: async (options) => {
            mic = options
            return { stop: () => {}, open: true, setMuted: () => {} }
        },
        onView: () => {},
        now: () => Date.now(),
        endOfUtteranceMs: 800,
        device: () => ({ ...here }),
        onSpoken: (uid, samples) => void spoken.push([uid, samples.length]),
    })
    await client.start()
    const wave = (loud: boolean) => new Float32Array(320).map((_, i) => (loud ? 0.3 * Math.sin(i / 3) : 0.0005))
    const mike = (ms: number, loud: boolean) => {
        for (let at = 0; at < ms; at += 20) {
            mic.onWindow(wave(loud))
            if (at % 100 === 0) mic.onChunk(new Int16Array(1600))
        }
    }
    const sentence = () => {
        mike(300, false)
        mike(1000, true)
        mike(1000, false)
    }
    const server = (frame: object) => client.onFrame({ live_voice: frame })
    const say = (text: string, final = false, generation = 1) => client.onFrame({ live_voice_say: { generation, seq: 0, text, final, history_uid: `m-${generation}` } })
    const texts = () => sent.filter((f) => 'live_voice_utterance_text' in f).map((f) => f.live_voice_utterance_text)
    const starts = (frames: Record<string, any>[]) => frames.filter((f) => 'live_voice_start' in f).map((f) => f.live_voice_start.device)
    return { client, sent, told, spoken, here, sentence, server, say, texts, starts, pass: (ms: number) => vi.advanceTimersByTimeAsync(ms) }
}
const second = async () => new Int16Array(16_000)

describe('a call that listens and speaks on this computer', () => {
    it('says what it does itself, and nothing where the server does it all', async () => {
        expect((await call({ hears: async () => '' })).starts).toBeDefined()
        const both = await call({ hears: async () => '', speaks: second })
        expect(both.starts(both.sent)).toEqual([{ hears: true, speaks: true }])
        const none = await call({})
        expect(none.starts(none.sent)).toEqual([undefined])
    })

    it('sends the recording as ever, then its words, also after hanging up', async () => {
        const answers: ((text: string) => void)[] = []
        const c = await call({ hears: () => new Promise((resolve) => answers.push(resolve)) })
        c.sentence()
        const kinds = c.sent.map((f) => Object.keys(f)[0])
        expect(kinds.filter((k) => k === 'live_voice_audio').length).toBeGreaterThan(5)
        expect(kinds.at(-1)).toBe('live_voice_utterance_end')
        answers[0]('hello')
        await c.pass(0)
        expect(c.texts()).toEqual([{ utterance_id: 'u-1', text: 'hello' }])

        c.sentence()
        c.client.stop()
        answers[1]('and bye')
        await c.pass(0)
        expect(c.texts()[1]).toEqual({ utterance_id: 'u-2', text: 'and bye' })
    })

    it('speaks the reply here, and is speaking until its sound is over', async () => {
        const c = await call({ speaks: second })
        c.server({ type: 'state', state: 'waiting', generation: 1 })
        c.say('Done.', true)
        await c.pass(10)
        expect(c.client.currentState).toBe('speaking')
        // The server is done with the reply as soon as it has sent the text.
        c.server({ type: 'state', state: 'listening', generation: 1 })
        expect(c.client.currentState).toBe('speaking')
        await c.pass(1100)
        expect(c.client.currentState).toBe('listening')
        expect(c.spoken).toEqual([['m-1', 16_000]])
    })

    it('goes quiet for a newer reply, and never picks up the old one', async () => {
        const c = await call({ speaks: second })
        c.say('Old.')
        await c.pass(500)
        c.server({ type: 'state', state: 'waiting', generation: 2 })
        expect(c.spoken).toEqual([['m-1', 8_000]])
        c.say('Old, still on its way.', true, 1)
        await c.pass(100)
        expect(c.client.currentState).toBe('waiting')
    })

    it('goes on in text when the voice fails, and tells the server', async () => {
        const c = await call({ hears: async () => '', speaks: async () => Promise.reject(new Error('no')) })
        c.say('One.')
        await c.pass(10)
        expect(c.client.currentView.voiceTrouble).toBe('failed')
        expect(c.starts(c.told)).toEqual([{ hears: true, speaks: false }])
        // Not again in this call, although the model is still there.
        c.client.deviceChanged()
        expect(c.told).toHaveLength(1)
    })

    it('speaks from the moment the voice is here', async () => {
        const c = await call({ hears: async () => '' })
        c.client.deviceChanged()
        expect(c.told).toEqual([])
        c.here.speaks = second
        c.client.deviceChanged()
        expect(c.starts(c.told)).toEqual([{ hears: true, speaks: true }])
        c.say('Hello.', true)
        await c.pass(10)
        expect(c.client.currentState).toBe('speaking')
    })

    it('stops at once when spoken replies are turned off', async () => {
        const c = await call({ speaks: second })
        c.say('Long.')
        await c.pass(300)
        c.client.setSpokenReplies(false)
        expect(c.client.currentState).toBe('listening')
        expect(c.spoken).toEqual([['m-1', 4_800]])
    })
})
