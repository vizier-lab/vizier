import { transport } from '../api/transport'

/** One per column of the player's display at its usual width. */
const COUNT = 48
/** Above this a recording is played without its shape: about two minutes of the recorder's WAV. */
const LIMIT = 4 * 1024 * 1024
/** Enough for loudness, and it keeps the decoded copy small. */
const RATE = 16_000
/** Quieter than this all through is silence, not a quiet voice to be scaled up. */
const SILENCE = 0.004

/**
 * How loud a recording is along its length, 0 to 1. Measured against its own loud parts, so a soft
 * voice and a close microphone both use the whole display; one bang doesn't flatten the rest.
 */
export function levelsOf(samples: Float32Array, count = COUNT): number[] {
    const loud = Array.from({ length: count }, (_, i) => {
        const from = Math.floor((i * samples.length) / count)
        const to = Math.floor(((i + 1) * samples.length) / count)
        let sum = 0
        for (let k = from; k < to; k++) sum += samples[k] * samples[k]
        return to > from ? Math.sqrt(sum / (to - from)) : 0
    })
    const top = [...loud].sort((a, b) => a - b)[Math.floor((count - 1) * 0.9)]
    if (!(top > SILENCE)) return loud.map(() => 0)
    return loud.map((l) => Math.min(1, l / top))
}

async function read(path: string): Promise<number[] | undefined> {
    if (typeof OfflineAudioContext === 'undefined') return undefined
    const stop = new AbortController()
    const res = await transport.fetchFile(path, { signal: stop.signal })
    if (!res.ok || Number(res.headers.get('content-length')) > LIMIT) {
        stop.abort()
        return undefined
    }
    const bytes = await res.arrayBuffer()
    if (bytes.byteLength > LIMIT) return undefined
    const audio = await new OfflineAudioContext(1, 1, RATE).decodeAudioData(bytes)
    return levelsOf(audio.getChannelData(0))
}

const known = new Map<string, Promise<number[] | undefined>>()

/** A recording's levels, read once per page. Undefined when they can't be: it still plays. */
export function audioLevels(path: string): Promise<number[] | undefined> {
    let levels = known.get(path)
    if (!levels) {
        levels = read(path).catch(() => {
            // It may only have been the connection: ask again the next time it is drawn.
            known.delete(path)
            return undefined
        })
        known.set(path, levels)
    }
    return levels
}
