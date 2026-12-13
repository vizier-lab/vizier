import { renderToString } from 'react-dom/server'
import { describe, expect, it, vi } from 'vitest'
import { newDraft } from '../../../lib/agentDraft'
import { Abilities } from './Abilities'

const build = vi.hoisted(() => ({ features: null as string[] | null }))
vi.mock('../../../stores/capabilities', async (original) => {
    const real = await original<typeof import('../../../stores/capabilities')>()
    return { ...real, useCapability: (name: string) => real.hasCapability(build.features, name) }
})

const voice = (features: string[]) => {
    build.features = features
    const form = { ...newDraft('custom').form, stt: true, tts: true, sttProvider: 'whisper', ttsProvider: 'kokoro' }
    return renderToString(<Abilities form={form} errors={{}} set={() => {}} open={{ voice: true }} onOpen={() => {}} />)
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
})
