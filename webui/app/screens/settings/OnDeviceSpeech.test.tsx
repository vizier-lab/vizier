// @vitest-environment happy-dom
import { act } from 'react'
import { createRoot, type Root } from 'react-dom/client'
import { afterEach, beforeEach, expect, it, vi } from 'vitest'
import type { SpeechStatus } from '../../api/transport'

const speech = vi.hoisted(() => ({ list: vi.fn(), onChange: vi.fn(async () => () => {}), remove: vi.fn(async () => {}), cancel: vi.fn(async () => {}), download: vi.fn(async () => {}) }))
vi.mock('../../api/transport', async (actual) => ({ ...(await actual<typeof import('../../api/transport')>()), transport: { desktop: { speech } } }))

import { OnDeviceSpeech } from './OnDeviceSpeech'

const model = (name: string, change: Partial<SpeechStatus>): SpeechStatus => ({ kind: name.startsWith('Kokoro') ? 'tts' : 'stt', name, state: 'ready', bytes: 100e6, done: 100e6, in_use: false, ...change })
let host: HTMLElement
let root: Root
beforeEach(() => {
    ;(globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true
    Object.defineProperty(Element.prototype, 'animate', { value: undefined, configurable: true })
    vi.clearAllMocks()
    host = document.body.appendChild(document.createElement('div'))
    root = createRoot(host)
})
afterEach(() => {
    act(() => root.unmount())
    host.remove()
})
const draw = async (models: SpeechStatus[]) => {
    speech.list.mockResolvedValue(models)
    await act(async () => root.render(<OnDeviceSpeech />))
}
const rows = () => [...host.querySelectorAll('li')].map((li) => li.textContent)
const press = (name: string) => act(async () => [...document.querySelectorAll('button')].find((b) => (b.getAttribute('aria-label') ?? b.textContent) === name)!.click())

it('lists what is here, with what can be done about each', async () => {
    await draw([
        model('ggml-small', { bytes: 488e6, done: 488e6 }),
        model('Kokoro-82M', { in_use: true }),
        model('ggml-medium', { state: 'downloading', done: 30e6 }),
        model('ggml-base', { state: 'failed', done: 0 }),
        model('ggml-tiny', { state: 'missing', done: 0 }),
    ])
    expect(rows()).toEqual(['ggml-smallListening488 MBDelete', 'Kokoro-82MSpeakingIn use on a call', 'ggml-mediumListening30%Cancel', 'ggml-baseListeningDownload failedTry again'])
})

it('says when there are none', async () => {
    await draw([model('ggml-tiny', { state: 'missing', done: 0 })])
    expect(host.textContent).toContain('No models yet. Vizier asks before it downloads one.')
})

it('deletes a model only after a yes', async () => {
    await draw([model('ggml-small', { bytes: 488e6, done: 488e6 })])
    await press('Delete ggml-small')
    expect(document.body.textContent).toContain('This frees 488 MB.')
    expect(speech.remove).not.toHaveBeenCalled()
    await press('Delete model')
    expect(speech.remove).toHaveBeenCalledWith('stt', 'ggml-small')
})
