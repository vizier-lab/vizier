import { describe, expect, it } from 'vitest'
import type { SpeechStatus } from '../../api/transport'
import { halfOf, hearingNeed, modelProgress, modelSize, voiceNeed, voiceOf } from './places'
import { NOTICE, segments } from './segments'

const speech = {
    hears: { runs: 'device' as const, model: 'ggml-small' },
    speaks: { runs: 'device' as const, model: 'Kokoro-82M', voice: 'af_heart', speed: 1 },
}
const at = (state: SpeechStatus['state']): SpeechStatus => ({ kind: 'stt', name: 'ggml-small', state, bytes: 1, done: 0, in_use: false })

describe('where speech runs', () => {
    it('reads a server from before the field as doing all of it', () => {
        expect(voiceOf({ stt: true, tts: false, live_voice: true })).toEqual({ speech: { hears: { runs: 'server' }, speaks: { runs: 'off' } }, live: true })
    })

    it('knows what an agent needs of this computer', () => {
        expect(hearingNeed(speech)).toEqual({ kind: 'stt', name: 'ggml-small' })
        expect(voiceNeed(speech)).toEqual({ kind: 'tts', name: 'Kokoro-82M', voice: 'af_heart' })
        expect(hearingNeed({ ...speech, hears: { runs: 'server' } })).toBeNull()
    })

    it('tells a browser from an app without the model', () => {
        const need = hearingNeed(speech)
        expect(halfOf('device', need, undefined, false)).toBe('elsewhere')
        expect(halfOf('device', need, undefined, true)).toBe('missing')
        expect(halfOf('device', need, at('downloading'), true)).toBe('missing')
        expect(halfOf('device', need, at('ready'), true)).toBe('ready')
        expect(halfOf('server', null, undefined, false)).toBe('server')
    })

    it('counts sizes in thousands', () => {
        expect(modelSize(487_601_967)).toBe('488 MB')
        expect(modelSize(1_624_555_275)).toBe('1.6 GB')
        expect(modelProgress(342_000_000, 815_000_000)).toBe('342 of 815 MB')
        expect(modelProgress(500_000_000, 1_624_555_275)).toBe('0.5 of 1.6 GB')
    })
})

// The same cases as `live_voice/segmenter.rs`.
describe('what is read aloud', () => {
    it('starts with one sentence, and never cuts a word', () => {
        const first = 'This opening sentence is about forty five characters long.'
        expect(segments(`${first} This second sentence is also about that long, roughly. A third.`)[0]).toBe(first)
        const wall = segments('antidisestablishmentarianism '.repeat(40))
        expect(wall.length).toBeGreaterThan(1)
        expect(wall.every((s) => s.length <= 400 && s.split(' ').every((w) => w === 'antidisestablishmentarianism'))).toBe(true)
    })

    it('says once that code, tables and links are on the screen', () => {
        const said = segments('Here is the fix.\n\n```rust\nfn main() {}\n```\n\n| a | b |\n|---|---|\n\nSee https://example.com for **the** rest.')
        expect(said).toEqual(['Here is the fix. See for the rest.', NOTICE])
        expect(segments('```\nSELECT 1;\n```')).toEqual([NOTICE])
        expect(segments('')).toEqual([])
    })
})
