import { describe, expect, it } from 'vitest'
import type { IntegrationEvent } from '../api/endpoints/integrations'
import { cardState, eventText, globalServerRow, mcpCategory, serverState, serversByTrouble, stateDetail } from './integrations'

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
    })

    it('puts an admin’s decision above the agent’s own switch', () => {
        for (const enabled of [true, false]) {
            expect(serverState({ state: 'turned_off' }, enabled)).toBe('turned-off')
            expect(cardState({ state: 'turned_off' }, enabled)).toBe('turned-off')
        }
    })

    it('says how a global server stands with the agent', () => {
        const row = { connected: false, status: null, name_taken: false }
        expect(globalServerRow(row)).toEqual({ state: 'disabled', label: 'Not connected' })
        expect(globalServerRow({ ...row, name_taken: true })).toEqual({ state: 'disabled', label: 'Name already in use' })
        expect(globalServerRow({ ...row, connected: true, status: { state: 'running', tools: 3 } })).toEqual({ state: 'connected' })
        expect(globalServerRow({ ...row, connected: true, status: { state: 'turned_off' } })).toEqual({ state: 'turned-off' })
    })

    it('says why and when to expect a retry', () => {
        const now = Date.parse('2026-10-23T10:00:00Z')
        expect(stateDetail({ state: 'reconnecting', last_error: 'timed out', next_retry_at: '2026-10-23T10:00:20Z' }, now)).toBe('timed out · retry in 20s')
        expect(stateDetail({ state: 'incomplete', missing: ['command'] })).toBe('needs command')
        expect(stateDetail({ state: 'running' })).toBeUndefined()
    })
})

describe('eventText', () => {
    const event = (patch: Partial<IntegrationEvent>): IntegrationEvent => ({
        id: '1', integration_name: 'filesystem', family: 'mcp', action: 'created', fields: [], actor_name: 'Ana', at: '', ...patch,
    })

    it('reads as a sentence', () => {
        expect(eventText(event({}))).toBe('added filesystem')
        expect(eventText(event({ action: 'connected', integration_name: 'github' }))).toBe('connected global server github')
        expect(eventText(event({ action: 'edited', fields: ['args'] }))).toBe('changed filesystem (args)')
        expect(eventText(event({ action: 'grant_on' }))).toBe('let the agent manage its own mcp integrations')
    })
})

describe('serversByTrouble', () => {
    it('puts what is down first and what is off last, each by name', () => {
        const server = (name: string, status: object, enabled = true) => ({ id: name, kind: 'mcp', family: 'mcp' as const, name, enabled, settings: {}, can_edit: true, status: status as never })
        const running = { state: 'running' }
        const list = [server('off', running, false), server('files_15', running), server('files_5', running), server('down', { state: 'unreachable', last_error: 'x' })]
        expect(serversByTrouble(list).map((s) => s.name)).toEqual(['down', 'files_5', 'files_15', 'off'])
    })
})
