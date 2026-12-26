// @vitest-environment happy-dom
import { act } from 'react'
import { createRoot, type Root } from 'react-dom/client'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'

const releaseForMessage = vi.hoisted(() => vi.fn())
vi.mock('../../lib/browser/handoff', async (original) => ({ ...(await original<object>()), releaseForMessage }))
vi.mock('../../lib/liveVoice/player', () => ({
    WebAudioPlayer: class {
        stop() {}
        close = async () => {}
    },
}))

import { forwardLiveVoiceFrame } from '../../lib/liveVoice/control'
import { useToasts } from '../../stores/toasts'
import { useLiveVoice } from './useLiveVoice'

let root: Root
function Call() {
    useLiveVoice({ agentId: 'oz', topicId: 't', message: { draft: undefined, choice: null } })
    return null
}
const hear = (frame: object) => act(async () => void forwardLiveVoiceFrame('oz', 't', { live_voice: frame }))

beforeEach(async () => {
    ;(globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true
    releaseForMessage.mockReset()
    root = createRoot(document.createElement('div'))
    await act(async () => root.render(<Call />))
})
afterEach(() => act(() => root.unmount()))

describe('a sentence said in a call', () => {
    it('gives a borrowed browser back once it is a message, and not for a cough', async () => {
        await hear({ type: 'heard', utterance_id: 'u-1', filename: 'u-1.wav', url: '/files/1' })
        await hear({ type: 'transcript', utterance_id: 'u-1', text: '', submitted: false })
        expect(releaseForMessage).not.toHaveBeenCalled()
        await hear({ type: 'transcript', utterance_id: 'u-2', text: 'go on', submitted: true, carried: true })
        expect(releaseForMessage).toHaveBeenCalledWith({ agentId: 'oz', topicId: 't' })
    })

    it('says why a sentence was refused', async () => {
        await hear({ type: 'transcript', utterance_id: 'u-1', text: '', submitted: false })
        await hear({ type: 'error', kind: 'refused', message: 'you may not choose a model' })
        expect(useToasts.getState().items.at(-1)).toMatchObject({ title: 'Not sent', message: 'you may not choose a model' })
    })
})
