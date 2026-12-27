import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { Mouth } from './mouth'

const RATE = 16

beforeEach(() => void vi.useFakeTimers({ now: 0 }))
afterEach(() => void vi.useRealTimers())

/** A voice that takes `takes` ms for each segment and says it in `lasts` ms. */
function harness({ takes = 10, lasts = 1000 } = {}) {
    let end = 0
    const log: string[] = []
    const said: string[] = []
    const heard: [string, number][] = []
    const voice = { takes, lasts, fails: false }
    const mouth = new Mouth({
        say: async (text) => {
            said.push(text)
            await new Promise((resolve) => setTimeout(resolve, voice.takes))
            if (voice.fails) throw new Error('no')
            return new Int16Array(voice.lasts * RATE)
        },
        player: {
            enqueue: (samples) => {
                const at = Math.max(Date.now(), end)
                end = at + samples.length / RATE
                return { audibleInMs: at - Date.now() }
            },
            stop: () => void (end = 0),
        },
        now: () => Date.now(),
        onSpeaking: (on) => void log.push(on ? 'speaking' : 'silent'),
        onHeard: (uid, samples) => void heard.push([uid, samples.length / RATE]),
        onTrouble: (trouble) => void log.push(trouble),
    })
    const add = (text: string, final = false, generation = 1) => mouth.add({ generation, seq: 0, text, final, history_uid: `m-${generation}` })
    return { mouth, add, log, said, heard, voice, pass: (ms: number) => vi.advanceTimersByTimeAsync(ms) }
}

describe('speaking on this computer', () => {
    it('speaks the segments in order and keeps the whole reply', async () => {
        const { mouth, add, log, said, heard, pass } = harness()
        add('One.')
        add('Two.', true)
        await pass(30)
        expect(said).toEqual(['One.', 'Two.'])
        expect(log).toEqual(['speaking'])
        await pass(2100)
        expect(log).toEqual(['speaking', 'silent'])
        expect(mouth.speaking).toBe(false)
        expect(heard).toEqual([['m-1', 2000]])
    })

    it('keeps only what was heard of an interrupted reply', async () => {
        const { mouth, add, log, heard, pass } = harness()
        add('One.')
        add('Two.', true)
        await pass(510)
        mouth.stop()
        expect(heard).toEqual([['m-1', 500]])
        expect(log).toEqual(['speaking', 'silent'])
        await pass(5000)
        expect(heard).toHaveLength(1)
    })

    it('says nothing of a reply that was cut before its first sound', async () => {
        const { mouth, add, log, said, heard, pass } = harness()
        add('Old.')
        await pass(5)
        mouth.stop()
        add('New.', true, 2)
        await pass(1100)
        expect(said).toEqual(['Old.', 'New.'])
        expect(heard).toEqual([['m-2', 1000]])
        expect(log.filter((l) => l === 'speaking')).toHaveLength(1)
    })

    it('does not make speech far ahead of what is heard', async () => {
        const { add, said, pass } = harness({ lasts: 5000 })
        for (let i = 0; i < 6; i++) add(`${i}`, i === 5)
        await pass(100)
        expect(said).toHaveLength(3)
        await pass(3000)
        expect(said).toHaveLength(4)
    })

    it('stops when the voice fails, and lets what is in the player play out', async () => {
        const { add, log, said, heard, voice, pass } = harness()
        add('One.')
        await pass(15)
        voice.fails = true
        add('Two.')
        add('Three.', true)
        await pass(20)
        expect(log).toEqual(['speaking', 'failed'])
        await pass(1000)
        expect(log).toEqual(['speaking', 'failed', 'silent'])
        expect(said).toHaveLength(2)
        expect(heard).toEqual([['m-1', 1000]])
    })

    it('gives up on a computer that speaks slower than it plays', async () => {
        const { add, log, pass } = harness({ takes: 1500 })
        for (let i = 0; i < 6; i++) add(`${i}`, i === 5)
        await pass(12_000)
        expect(log).toEqual(['speaking', 'slow', 'silent'])
    })

    it('forgives the first segment, which may load the model', async () => {
        const { add, log, voice, pass } = harness({ takes: 9000 })
        add('One.')
        await pass(9000)
        voice.takes = 100
        for (let i = 0; i < 5; i++) add(`${i}`, i === 4)
        await pass(8000)
        expect(log).toEqual(['speaking', 'silent'])
    })
})
