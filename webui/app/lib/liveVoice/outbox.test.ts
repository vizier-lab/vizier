import { describe, expect, it } from 'vitest'
import { withMessage } from './outbox'

const end = (id: string) => ({ live_voice_utterance_end: { utterance_id: id } })
const speech = (id: string) => ({ live_voice_speech_start: { utterance_id: id } })
const settle = () => new Promise((done) => setTimeout(done))

function setup() {
    const sent: object[] = []
    const answers: ((ok: boolean) => void)[] = []
    let note = 'first'
    const send = withMessage(
        (frame) => {
            sent.push(frame)
            return true
        },
        { before: () => new Promise((done) => answers.push(done)), parts: () => ({ references: [{ kind: 'file', name: note }] }) }
    )
    return { sent, answers, send, say: (n: string) => (note = n) }
}

describe('a call that carries its client', () => {
    it('gives each finished sentence what a message would carry, and the start nothing', async () => {
        const c = setup()
        c.send({ live_voice_start: { language: 'id' } })
        c.send(end('u-1'))
        c.say('second')
        c.answers[0](true)
        await settle()
        expect(c.sent).toEqual([
            { live_voice_start: { language: 'id' } },
            { live_voice_utterance_end: { utterance_id: 'u-1', metadata: { replying_to: [{ file: 'second' }] } } },
        ])
    })

    it('turns replies off after the sentence said before it, not ahead of it', async () => {
        const c = setup()
        const off = { live_voice_replies: { spoken: false } }
        c.send(end('u-1'))
        c.send(off)
        expect(c.sent).toEqual([])
        c.answers[0](true)
        await settle()
        expect(c.sent[1]).toEqual(off)
    })

    it('keeps what follows a waiting sentence behind it, a second sentence included', async () => {
        const c = setup()
        c.send(end('u-1'))
        c.send(speech('u-2'))
        c.send(end('u-2'))
        c.send(speech('u-3'))
        expect(c.sent).toEqual([])
        c.answers[0](true)
        await settle()
        expect(c.sent.map((f) => Object.keys(f)[0])).toEqual(['live_voice_utterance_end', 'live_voice_speech_start'])
        c.answers[1](true)
        await settle()
        expect(c.sent.slice(2)).toEqual([{ live_voice_utterance_end: { utterance_id: 'u-2', metadata: { replying_to: [{ file: 'first' }] } } }, speech('u-3')])
    })

    it('drops a sentence that may not go, and goes on listening', async () => {
        const c = setup()
        c.send(end('u-1'))
        c.send(speech('u-2'))
        c.answers[0](false)
        await settle()
        expect(c.sent).toEqual([speech('u-2')])
    })

    it('hangs up at once, and the waiting sentence is not sent afterwards', async () => {
        const c = setup()
        c.send(end('u-1'))
        c.send({ live_voice_stop: {} })
        c.answers[0](true)
        await settle()
        expect(c.sent).toEqual([{ live_voice_stop: {} }])
    })

    it('sends a sentence at once when the host does nothing before it', () => {
        const sent: object[] = []
        const send = withMessage((frame) => !!sent.push(frame), { parts: (id) => ({ choice: { effort: 'high' }, attachments: [{ filename: id }] }) })
        expect(send(end('u-1'))).toBe(true)
        expect(sent).toEqual([
            { live_voice_utterance_end: { utterance_id: 'u-1', effort_override: 'high', metadata: null, attachments: [{ filename: 'u-1' }] } },
        ])
    })
})
