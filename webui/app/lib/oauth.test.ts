import { describe, expect, it } from 'vitest'
import type { IntegrationItem, IntegrationState } from '../api/endpoints/integrations'
import { pollOAuthIntegration } from './oauth'

const item = (status: IntegrationState): IntegrationItem => ({
    id: 'i1',
    kind: 'google_workspace',
    family: 'addon',
    name: 'Google Workspace',
    enabled: true,
    settings: {},
    status,
    can_edit: true,
})

describe('pollOAuthIntegration', () => {
    it('waits until the integration is running', async () => {
        const states: IntegrationState[] = [
            { state: 'incomplete', missing: ['refresh_token'] },
            { state: 'connecting' },
            { state: 'running' },
        ]
        let calls = 0
        const found = await pollOAuthIntegration(
            async () => item(states[Math.min(calls++, states.length - 1)]),
            { wait: async () => {}, now: () => 0, timeoutMs: 1000 }
        )
        expect(calls).toBe(3)
        expect(found?.status.state).toBe('running')
    })

    it('also stops on needs_attention so the card can show the reason', async () => {
        const found = await pollOAuthIntegration(
            async () => item({ state: 'needs_attention', reason: 'consent_required' }),
            { wait: async () => {}, now: () => 0, timeoutMs: 1000 }
        )
        expect(found?.status).toMatchObject({ state: 'needs_attention', reason: 'consent_required' })
    })

    it('gives up at the timeout instead of polling forever', async () => {
        let clock = 0
        let calls = 0
        const found = await pollOAuthIntegration(
            async () => {
                calls += 1
                return item({ state: 'connecting' })
            },
            { intervalMs: 10, timeoutMs: 25, now: () => clock, wait: async (ms) => { clock += ms } }
        )
        expect(found).toBeUndefined()
        expect(calls).toBe(3)
    })

    it('stops when the dialog that started it closes', async () => {
        let stopped = false
        const found = await pollOAuthIntegration(
            async () => {
                stopped = true
                return item({ state: 'connecting' })
            },
            { stopped: () => stopped, wait: async () => {}, now: () => 0, timeoutMs: 1000 }
        )
        expect(found).toBeUndefined()
    })
})
