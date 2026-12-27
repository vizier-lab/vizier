// @vitest-environment happy-dom
import { MotionGlobalConfig } from 'motion/react'
import { act } from 'react'
import { createRoot, type Root } from 'react-dom/client'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import type { SpeechStatus } from '../../api/transport'

vi.mock('../../api/client', async (original) => ({ ...(await original<object>()), api: { get: () => Promise.resolve([]) } }))
const uploadFile = vi.hoisted(() => vi.fn(async () => ({ filename: 'voice-message.wav', content: { local: '/files/a' } })))
vi.mock('../../lib/upload', async (original) => ({ ...(await original<object>()), uploadFile }))
vi.mock('../../lib/wavRecorder', async (original) => ({
    ...(await original<object>()),
    WavRecorder: {
        start: async () => {
            const recorder = {
                state: 'recording',
                onstop: null as ((blob: Blob) => void) | null,
                cancel() {
                    recorder.state = 'inactive'
                },
                stop() {
                    recorder.state = 'inactive'
                    const blob = new Blob(['wav'])
                    recorder.onstop?.(blob)
                    return blob
                },
            }
            return recorder
        },
    },
}))
const app = vi.hoisted(() => ({ desktop: true, state: {} as Record<string, SpeechStatus>, download: vi.fn() }))
vi.mock('../../api/transport', async (actual) => ({
    ...(await actual<typeof import('../../api/transport')>()),
    transport: {
        get desktop() {
            return app.desktop
                ? { speech: { status: async (kind: string) => app.state[kind], download: app.download, cancel: async () => {}, onChange: async () => () => {} } }
                : undefined
        },
    },
}))

import { useSpeech } from '../../stores/speech'
import { Composer } from './Composer'
import type { VoiceHere } from './useAgentVoice'

MotionGlobalConfig.skipAnimations = true

const missing = (kind: 'stt' | 'tts', bytes: number): SpeechStatus => ({ kind, name: kind === 'stt' ? 'ggml-small' : 'Kokoro-82M', state: 'missing', bytes, done: 0, in_use: false })
const listen = vi.fn<(recording: Blob) => Promise<string>>()
const HERE: VoiceHere = {
    hears: 'ready',
    speaks: 'ready',
    live: true,
    hearing: { kind: 'stt', name: 'ggml-small' },
    voice: { kind: 'tts', name: 'Kokoro-82M', voice: 'af' },
    device: () => ({ hears: listen }),
}
const onSendAudio = vi.fn()
const onTalk = vi.fn()

let host: HTMLElement
let root: Root
beforeEach(() => {
    ;(globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true
    vi.stubGlobal('localStorage', { getItem: () => null, setItem: () => {}, removeItem: () => {} })
    vi.stubGlobal('MediaRecorder', class {})
    Object.defineProperty(navigator, 'mediaDevices', { value: { getUserMedia: async () => ({ getTracks: () => [] }) }, configurable: true })
    vi.clearAllMocks()
    app.desktop = true
    app.state = { stt: missing('stt', 488e6), tts: missing('tts', 327e6) }
    useSpeech.setState({ asks: {}, statuses: {} })
    host = document.body.appendChild(document.createElement('div'))
    root = createRoot(host)
})
afterEach(() => {
    act(() => root.unmount())
    host.remove()
    vi.unstubAllGlobals()
})

const draw = (agentVoice: VoiceHere) =>
    act(async () =>
        root.render(
            <Composer agentId="ada" agentName="Ada" agentVoice={agentVoice} busy={false} onTalk={onTalk} onSend={() => {}} onSendAudio={onSendAudio} onCommand={() => {}} onStop={() => {}} />
        )
    )
const button = (label: string) => [...document.querySelectorAll('button')].find((b) => (b.getAttribute('aria-label') ?? b.textContent ?? '').startsWith(label))
const press = (label: string) => act(async () => button(label)!.click())
const item = (label: string) => [...document.querySelectorAll<HTMLElement>('[role^=menuitem]')].find((i) => i.textContent?.startsWith(label))!
const choose = async (label: string) => {
    await press('Add to the message')
    await act(async () => item(label).click())
}
const record = async () => {
    await choose('Record a voice message')
    await press('Stop and listen')
}

describe('a voice message to an agent that listens on this computer', () => {
    it('is sent with its words', async () => {
        await draw(HERE)
        listen.mockResolvedValue(' Buy milk. ')
        await record()
        await press('Send')
        expect(onSendAudio).toHaveBeenCalledWith(expect.objectContaining({ filename: 'voice-message.wav' }), [], 'Buy milk.')
        expect(button('Discard recording')).toBeUndefined()
    })

    it('shows that it listens, and sends nothing that was discarded meanwhile', async () => {
        await draw(HERE)
        let answer!: (text: string) => void
        listen.mockReturnValue(new Promise((resolve) => (answer = resolve)))
        await record()
        await press('Send')
        expect(host.textContent).toContain('Transcribing…')
        await press('Discard recording')
        await act(async () => answer('Too late.'))
        expect(uploadFile).not.toHaveBeenCalled()
        expect(onSendAudio).not.toHaveBeenCalled()
    })

    it('keeps the recording when it cannot be transcribed, and tries again', async () => {
        await draw(HERE)
        listen.mockRejectedValueOnce({ code: 'failed', message: 'x' }).mockResolvedValueOnce('Hello.')
        await record()
        await press('Send')
        expect(host.textContent).toContain('Couldn’t transcribe this. Your recording is still here.')
        await press('Try again')
        expect(onSendAudio).toHaveBeenCalledTimes(1)
    })

    it('is not sent when nothing was said', async () => {
        await draw(HERE)
        listen.mockResolvedValue('  ')
        await record()
        await press('Send')
        expect(host.textContent).toContain('No speech heard. Nothing was sent.')
        expect(uploadFile).not.toHaveBeenCalled()
        await press('Record again')
        expect(button('Stop and listen')).toBeDefined()
    })

    it('is not listened to twice when only the upload failed', async () => {
        await draw(HERE)
        listen.mockResolvedValue('Hello.')
        uploadFile.mockRejectedValueOnce(new Error('offline'))
        await record()
        await press('Send')
        expect(onSendAudio).not.toHaveBeenCalled()
        await press('Send')
        expect(listen).toHaveBeenCalledTimes(1)
        expect(onSendAudio).toHaveBeenCalledTimes(1)
    })
})

describe('an agent whose speech models are not here', () => {
    const NOT_YET: VoiceHere = { ...HERE, hears: 'missing', speaks: 'missing', device: () => ({}) }

    it('asks with the size before a call, and starts none by itself', async () => {
        await draw(NOT_YET)
        await press('Start live voice')
        expect(host.textContent).toContain('Download Ada’s speech models?')
        expect(host.textContent).toContain('Download 815 MB')
        expect(onTalk).not.toHaveBeenCalled()

        app.download.mockImplementation(async (kind: string) => void (app.state[kind] = { ...app.state[kind], state: 'ready', done: app.state[kind].bytes }))
        await press('Download 815 MB')
        expect(host.textContent).toContain('Ready to talk')
        expect(onTalk).not.toHaveBeenCalled()
        await press('Start call')
        expect(onTalk).toHaveBeenCalledTimes(1)
        expect(host.textContent).not.toContain('Ready to talk')
    })

    it('says how much room is missing', async () => {
        await draw(NOT_YET)
        await press('Start live voice')
        app.download.mockRejectedValue({ code: 'no_space', needed: 488e6, free: 310e6 })
        await press('Download 815 MB')
        expect(host.textContent).toContain('Ada’s speech models need 815 MB, and only 310 MB is free. Free up at least 505 MB, then try again.')
    })

    it('asks only for the listening model of an agent whose voice is hosted', async () => {
        await draw({ ...NOT_YET, speaks: 'server', voice: null })
        await choose('Record a voice message')
        expect(host.textContent).toContain('Download Ada’s speech model?')
        expect(host.textContent).toContain('Ada listens on this computer, not on the server. You download the model once, for every agent that uses it.')
        await press('Not now')
        expect(host.textContent).not.toContain('Download Ada')
    })

    it('starts a call without the voice', async () => {
        await draw({ ...HERE, speaks: 'missing' })
        await press('Start live voice')
        expect(onTalk).toHaveBeenCalledTimes(1)
    })
})

describe('in a browser', () => {
    it('keeps the choices in sight, and says what works instead', async () => {
        app.desktop = false
        await draw({ ...HERE, hears: 'elsewhere', speaks: 'elsewhere', device: () => ({}) })
        await press('Add to the message')
        expect(item('Record a voice message').getAttribute('aria-disabled')).toBe('true')
        expect(item('Ask for a spoken reply').textContent).toContain('Desktop app only')
        await press('Live voice needs the desktop app')
        expect(host.textContent).toContain('Talking to Ada needs the desktop app')
        expect(onTalk).not.toHaveBeenCalled()
    })
})
