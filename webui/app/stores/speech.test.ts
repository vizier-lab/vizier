import { beforeEach, describe, expect, it, vi } from 'vitest'
import type { SpeechStatus } from '../api/transport'

const app = vi.hoisted(() => ({
    models: {} as Record<string, SpeechStatus>,
    tell: undefined as ((s: SpeechStatus) => void) | undefined,
    desktop: true,
    speech: {
        status: vi.fn(),
        download: vi.fn(),
        cancel: vi.fn(async () => {}),
        onChange: vi.fn(),
    },
}))
vi.mock('../api/transport', async (actual) => ({
    ...(await actual<typeof import('../api/transport')>()),
    transport: {
        get desktop() {
            return app.desktop ? { speech: app.speech } : undefined
        },
    },
}))
app.speech.onChange.mockImplementation(async (fn: (s: SpeechStatus) => void) => {
    app.tell = fn
    return () => {}
})

import { needKey, type Need } from '../lib/speech/places'
import { useSpeech } from './speech'

const HEARING: Need = { kind: 'stt', name: 'ggml-small' }
const VOICE: Need = { kind: 'tts', name: 'Kokoro-82M', voice: 'af_heart' }
const model = (kind: 'stt' | 'tts', state: SpeechStatus['state'], bytes: number, done = 0): SpeechStatus => ({
    kind,
    name: kind === 'stt' ? 'ggml-small' : 'Kokoro-82M',
    state,
    bytes,
    done,
    in_use: false,
})
const ask = () => useSpeech.getState().asks.ada
const flush = () => new Promise((resolve) => setTimeout(resolve, 0))
let finish: (e?: unknown) => void

beforeEach(() => {
    app.desktop = true
    app.models = { stt: model('stt', 'missing', 488e6), tts: model('tts', 'missing', 327e6) }
    app.speech.status.mockImplementation(async (kind: string) => app.models[kind])
    app.speech.download.mockReset().mockImplementation(
        (kind: 'stt' | 'tts') =>
            new Promise<void>((resolve, reject) => {
                finish = (e) => {
                    if (e) return reject(e)
                    app.models[kind] = { ...app.models[kind], state: 'ready', done: app.models[kind].bytes }
                    resolve()
                }
            })
    )
    app.speech.cancel.mockClear()
    useSpeech.setState({ asks: {}, statuses: {} })
})

describe('getting speech models', () => {
    it('asks first, downloads one after another, and then waits for the person', async () => {
        const store = useSpeech.getState()
        expect(await store.ask('ada', 'call', [HEARING, VOICE])).toBe(false)
        expect(ask()).toMatchObject({ stage: 'asking', needs: [HEARING, VOICE] })
        expect(app.speech.download).not.toHaveBeenCalled()

        void store.download('ada')
        await flush()
        expect(ask()?.stage).toBe('downloading')
        expect(app.speech.download.mock.calls).toEqual([['stt', 'ggml-small', undefined]])
        finish()
        await flush()
        expect(app.speech.download).toHaveBeenLastCalledWith('tts', 'Kokoro-82M', 'af_heart')
        finish()
        await flush()
        expect(ask()?.stage).toBe('ready')
    })

    it('needs no question when the models are here', async () => {
        app.models.stt = model('stt', 'ready', 1, 1)
        expect(await useSpeech.getState().ask('ada', 'call', [HEARING])).toBe(true)
        expect(ask()).toBeUndefined()
    })

    it('gets another voice for a model that is here without asking', async () => {
        app.models.tts = model('tts', 'missing', 327e6, 326.5e6)
        const ready = useSpeech.getState().ask('ada', 'replies', [VOICE])
        await flush()
        expect(ask()).toBeUndefined()
        finish()
        expect(await ready).toBe(true)
    })

    it('answers a switch once the download is over, and no when it is put away', async () => {
        const store = useSpeech.getState()
        const first = store.ask('ada', 'replies', [VOICE])
        await flush()
        store.dismiss('ada')
        expect(await first).toBe(false)

        const second = store.ask('ada', 'replies', [VOICE])
        await flush()
        void store.download('ada')
        await flush()
        finish()
        expect(await second).toBe(true)
        expect(ask()).toBeUndefined()
    })

    it('says why it failed and can be tried again', async () => {
        const store = useSpeech.getState()
        await store.ask('ada', 'record', [HEARING])
        void store.download('ada')
        await flush()
        finish({ code: 'offline' })
        await flush()
        expect(ask()).toMatchObject({ stage: 'failed', error: { code: 'offline' } })
        void store.download('ada')
        await flush()
        finish()
        await flush()
        expect(ask()).toMatchObject({ want: 'record', stage: 'ready' })
    })

    it('goes away when the person cancels', async () => {
        const store = useSpeech.getState()
        await store.ask('ada', 'call', [HEARING])
        void store.download('ada')
        await flush()
        store.cancel('ada')
        expect(app.speech.cancel).toHaveBeenCalledWith('stt', 'ggml-small')
        finish({ code: 'cancelled' })
        await flush()
        expect(ask()).toBeUndefined()
    })

    it('joins a download that runs already', async () => {
        app.models.stt = model('stt', 'downloading', 488e6, 100e6)
        await useSpeech.getState().ask('ada', 'call', [HEARING])
        expect(ask()?.stage).toBe('downloading')
    })

    it('says that a browser cannot, and asks nothing of it', async () => {
        app.desktop = false
        expect(await useSpeech.getState().ask('ada', 'call', [HEARING])).toBe(false)
        expect(ask()?.stage).toBe('elsewhere')
    })

    it('follows a download that another window started, and reads the end of it with its own voice', async () => {
        await useSpeech.getState().follow([VOICE])
        app.tell!(model('tts', 'downloading', 327e6, 5e6))
        expect(useSpeech.getState().statuses[needKey(VOICE)].done).toBe(5e6)
        app.models.tts = model('tts', 'missing', 327e6, 326e6)
        app.tell!(model('tts', 'ready', 327e6, 327e6))
        await flush()
        expect(useSpeech.getState().statuses[needKey(VOICE)].state).toBe('missing')
    })
})
