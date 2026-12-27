import { renderToString } from 'react-dom/server'
import { describe, expect, it, vi } from 'vitest'
import { newDraft } from '../../../lib/agentDraft'
import { useCapabilities } from '../../../stores/capabilities'
import { Abilities } from './Abilities'

const build = vi.hoisted(() => ({ features: null as string[] | null }))
vi.mock('../../../stores/capabilities', async (original) => {
    const real = await original<typeof import('../../../stores/capabilities')>()
    return { ...real, useCapability: (name: string) => real.hasCapability(build.features, name) }
})

const voice = (features: string[]) => {
    build.features = features
    const form = { ...newDraft('custom').form, stt: true, tts: true, sttProvider: 'whisper', ttsProvider: 'kokoro' }
    return renderToString(<Abilities form={form} errors={{}} set={() => {}} open={{ voice: true }} onOpen={() => {}} />).replaceAll('<!-- -->', '')
}

describe('local speech by build', () => {
    it('offers Kokoro and Whisper with provider/media', () => {
        const html = voice(['provider/media'])
        expect(html).toContain('Kokoro-82M')
        expect(html).toContain('ggml-small')
    })

    it('shows neither without it', () => {
        const html = voice(['addon/docker'])
        expect(html).not.toContain('Kokoro')
        expect(html).not.toContain('Whisper')
        expect(html).not.toContain('ggml-')
    })

    it('says that they work only in the desktop app where the server leaves them to it', () => {
        expect(voice(['provider/media'])).not.toContain('each person’s computer')
        // Server rendering reads a store's first state.
        const first = useCapabilities.getInitialState()
        const before = first.localSpeech
        first.localSpeech = 'device'
        expect(voice(['provider/media'])).toContain('Whisper and Kokoro run on each person’s computer, so they work only in the desktop app.')
        first.localSpeech = before
    })
})
