import { describe, expect, it } from 'vitest'
import type { IntegrationEvent } from '../api/endpoints/integrations'
import {
    attentionMessage,
    attentionReason,
    cardState,
    eventText,
    hasGrant,
    mcpCategory,
    serverState,
    stateDetail,
} from './integrations'

describe('mcpCategory', () => {
    it('keeps the server name unless a built-in category has it', () => {
        expect(mcpCategory('filesystem')).toBe('filesystem')
        expect(mcpCategory('memory')).toBe('memory_mcp')
        expect(mcpCategory('brave_search')).toBe('brave_search_mcp')
    })
})

describe('states', () => {
    it('is disabled whenever the switch is off', () => {
        expect(serverState({ state: 'running' }, false)).toBe('disabled')
        expect(cardState({ state: 'running' }, false)).toBe('disabled')
    })

    it('maps what the agent sees to the design states', () => {
        expect(serverState({ state: 'running', tools: 3 }, true)).toBe('connected')
        expect(serverState({ state: 'reconnecting', last_error: 'x' }, true)).toBe('reconnecting')
        expect(serverState({ state: 'unreachable', last_error: 'x' }, true)).toBe('failed')
        expect(cardState({ state: 'failed', last_error: 'bad token' }, true)).toBe('failed')
        expect(cardState({ state: 'running' }, true)).toBe('reading')
        expect(cardState({ state: 'needs_attention', reason: 'invalid_grant' }, true)).toBe('needs_attention')
        expect(serverState({ state: 'needs_attention', reason: 'invalid_grant' }, true)).toBe('failed')
    })

    it('says why and when to expect a retry', () => {
        const now = Date.parse('2026-10-23T10:00:00Z')
        expect(stateDetail({ state: 'reconnecting', last_error: 'timed out', next_retry_at: '2026-10-23T10:00:20Z' }, now)).toBe('timed out · retry in 20s')
        expect(stateDetail({ state: 'incomplete', missing: ['command'] })).toBe('needs command')
        expect(stateDetail({ state: 'running' })).toBeUndefined()
        expect(stateDetail({ state: 'needs_attention', reason: 'consent_required' })).toBe(
            'Google consent is needed for the services switched on; connect the account again.'
        )
    })

    it('gives attention a fixed sentence and a reason from either field', () => {
        expect(attentionMessage('invalid_grant')).toBe('Sign in to Google again to reconnect this account.')
        expect(attentionMessage('client_rejected')).toBe('Google refused the OAuth client id or secret; check them and connect again.')
        expect(attentionMessage('something_new')).toBe('This integration needs a person to check it.')
        expect(attentionMessage(null)).toBeUndefined()
        expect(attentionReason({ attention: 'account_mismatch', status: { state: 'running' } })).toBe('account_mismatch')
        expect(attentionReason({ attention: null, status: { state: 'needs_attention', reason: 'invalid_grant' } })).toBe('invalid_grant')
    })

    it('tells a granted OAuth account from an empty one', () => {
        expect(hasGrant({})).toBe(false)
        expect(hasGrant({ refresh_token: '••••abcd' })).toBe(true)
        expect(hasGrant({ account: 'person@example.com' })).toBe(true)
    })
})

describe('eventText', () => {
    const event = (patch: Partial<IntegrationEvent>): IntegrationEvent => ({
        id: '1', integration_name: 'filesystem', family: 'mcp', action: 'created', fields: [], actor_name: 'Ana', at: '', ...patch,
    })

    it('reads as a sentence', () => {
        expect(eventText(event({}))).toBe('added filesystem')
        expect(eventText(event({ action: 'edited', fields: ['args'] }))).toBe('changed filesystem (args)')
        expect(eventText(event({ action: 'grant_on' }))).toBe('let the agent manage its own mcp integrations')
    })
})
