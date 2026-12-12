import { describe, expect, it } from 'vitest'
import type { ProviderSummary } from '../../api/endpoints/catalogue'
import { firstRunCase, hasChatProvider } from './FirstRun'

const provider = (id: string, status: 'connected' | 'missing', kind = 'api') => ({ id, kind, connection: { status } }) as unknown as ProviderSummary

describe('the first run', () => {
    it('offers both steps to someone who may add providers and create agents', () => {
        expect(firstRunCase(['agents:create', 'settings:providers'], false)).toBe('setup')
    })

    it('goes straight to creating when a provider is connected', () => {
        expect(firstRunCase(['agents:create'], true)).toBe('setup')
    })

    it('asks for an admin when no provider is connected and the person can’t connect one', () => {
        expect(firstRunCase(['agents:create'], false)).toBe('ask-admin')
    })

    it('tells someone who may not create agents to ask for one to be shared', () => {
        expect(firstRunCase(['settings:providers'], true)).toBe('guest')
    })

    it('counts only a connected provider of chat models', () => {
        expect(hasChatProvider([provider('openai', 'missing'), provider('elevenlabs', 'connected', 'media')])).toBe(false)
        expect(hasChatProvider([provider('anthropic', 'connected')])).toBe(true)
    })
})
