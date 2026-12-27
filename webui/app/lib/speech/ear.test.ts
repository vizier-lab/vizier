import { describe, expect, it } from 'vitest'
import { Ear } from './ear'

const flush = () => new Promise((resolve) => setTimeout(resolve, 0))

function harness() {
    const sent: object[] = []
    const asked: { size: number; answer: (text: string) => void; fail: () => void }[] = []
    const line = { up: true }
    const ear = new Ear({
        transcribe: (recording) => new Promise((answer, reject) => asked.push({ size: recording.size, answer, fail: () => reject(new Error('no')) })),
        send: (frame) => line.up && !!sent.push(frame),
    })
    const say = (id: string, samples = 1600) => {
        ear.start(id)
        ear.chunk(new Int16Array(samples))
        ear.end(id)
    }
    return { ear, sent, asked, line, say }
}
const text = (id: string, words: string) => ({ live_voice_utterance_text: { utterance_id: id, text: words } })

describe('listening on this computer', () => {
    it('sends the words of each sentence, one at a time and in order', async () => {
        const { sent, asked, say } = harness()
        say('u-1')
        say('u-2', 3200)
        expect(asked.map((a) => a.size)).toEqual([44 + 3200])
        asked[0].answer(' first ')
        await flush()
        expect(sent).toEqual([text('u-1', 'first')])
        expect(asked[1].size).toBe(44 + 6400)
        asked[1].answer('')
        await flush()
        // Nothing heard is said too: the server waits for an answer.
        expect(sent[1]).toEqual(text('u-2', ''))
    })

    it('says when it could not listen, and goes on with the next sentence', async () => {
        const { sent, asked, say } = harness()
        say('u-1')
        say('u-2')
        asked[0].fail()
        await flush()
        expect(sent).toEqual([{ live_voice_utterance_text: { utterance_id: 'u-1', error: 'recognition failed' } }])
        expect(asked).toHaveLength(2)
    })

    it('hears nothing in a cough, and nothing twice', () => {
        const { ear, asked, say } = harness()
        ear.start('u-1')
        ear.chunk(new Int16Array(10))
        ear.drop()
        ear.end('u-1')
        expect(asked).toHaveLength(0)
        // The server closed it at its limit; the page ends it later as well.
        say('u-2')
        ear.end('u-2')
        expect(asked).toHaveLength(1)
    })

    it('does not listen to a sentence the server did not take', async () => {
        const { ear, asked, say } = harness()
        say('u-1')
        say('u-2')
        ear.forget('u-2')
        asked[0].answer('one')
        await flush()
        expect(asked).toHaveLength(1)
    })

    it('keeps the words while the connection is down', async () => {
        const { ear, sent, asked, line, say } = harness()
        line.up = false
        say('u-1')
        asked[0].answer('later')
        await flush()
        expect(sent).toEqual([])
        line.up = true
        ear.flush()
        expect(sent).toEqual([text('u-1', 'later')])
    })
})
