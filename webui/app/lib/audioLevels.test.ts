import { afterEach, describe, expect, it, vi } from 'vitest'

const fetchFile = vi.hoisted(() => vi.fn())
vi.mock('../api/transport', () => ({ transport: { fetchFile } }))

import { audioLevels, levelsOf } from './audioLevels'

/** `parts` stretches of equal length, each at one loudness. */
const sound = (...parts: number[]) => Float32Array.from(parts.flatMap((p) => Array.from({ length: 100 }, (_, i) => (i % 2 ? p : -p))))

describe('the shape of a recording', () => {
    it('follows its quiet and loud parts, whatever the microphone', () => {
        const loud = levelsOf(sound(0, 0.4, 0.8, 0.8), 4)
        const soft = levelsOf(sound(0, 0.04, 0.08, 0.08), 4)
        expect(loud.map((l) => +l.toFixed(2))).toEqual([0, 0.5, 1, 1])
        expect(soft.map((l) => +l.toFixed(2))).toEqual([0, 0.5, 1, 1])
    })

    it('is not flattened by one bang', () => {
        const levels = levelsOf(sound(...Array(19).fill(0.1), 1), 20)
        expect(levels[0]).toBeCloseTo(1)
        expect(levels[19]).toBe(1)
    })

    it('is still for silence and for nothing', () => {
        expect(levelsOf(sound(0.001, 0.002), 2)).toEqual([0, 0])
        expect(levelsOf(new Float32Array(0), 3)).toEqual([0, 0, 0])
    })
})

describe('reading it', () => {
    afterEach(() => {
        vi.unstubAllGlobals()
        fetchFile.mockReset()
    })
    const decoding = () =>
        vi.stubGlobal('OfflineAudioContext', class {
            decodeAudioData = async () => ({ getChannelData: () => sound(0.1, 0.5) })
        })

    it('fetches a recording once', async () => {
        decoding()
        fetchFile.mockResolvedValue(new Response(new Uint8Array(8)))
        const [a, b] = await Promise.all([audioLevels('/files/once'), audioLevels('/files/once')])
        expect(a).toHaveLength(48)
        expect(b).toBe(a)
        expect(fetchFile).toHaveBeenCalledTimes(1)
    })

    it('leaves a long one alone', async () => {
        decoding()
        fetchFile.mockResolvedValue(new Response(new Uint8Array(8), { headers: { 'content-length': '9000000' } }))
        expect(await audioLevels('/files/long')).toBeUndefined()
    })

    it('tries again after a failure', async () => {
        decoding()
        fetchFile.mockRejectedValueOnce(new Error('offline'))
        expect(await audioLevels('/files/retry')).toBeUndefined()
        fetchFile.mockResolvedValue(new Response(new Uint8Array(8)))
        expect(await audioLevels('/files/retry')).toHaveLength(48)
    })
})
