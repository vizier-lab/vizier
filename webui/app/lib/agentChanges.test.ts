import { describe, expect, it } from 'vitest'
import type { AgentChange } from '../api/endpoints/agentChanges'
import { changeText, filterOptions } from './agentChanges'

const change = (over: Partial<AgentChange> = {}): AgentChange => ({
    id: '1',
    at: '2026-12-11T10:00:00+08:00',
    action: 'edited',
    agent_id: 'research',
    agent_name: 'Research',
    agent_exists: true,
    via_agent_id: 'steward',
    via_agent_name: 'Steward',
    asked_by_name: 'alice',
    fields: [],
    target: null,
    ...over,
})

describe('changeText', () => {
    it('names the settings as the Config page does', () => {
        expect(changeText(change({ fields: ['provider', 'model'] }), 'alice')).toBe('Provider and model changed by Steward, asked by you')
        expect(changeText(change({ fields: ['system_prompt'] }), 'bob')).toBe('System prompt changed by Steward, asked by alice')
        expect(changeText(change({ fields: ['tools.read_image'] }), 'bob')).toBe('Read image changed by Steward, asked by alice')
        expect(changeText(change(), 'alice')).toBe('Settings changed by Steward, asked by you')
    })

    it('counts the settings past three', () => {
        expect(changeText(change({ fields: ['name', 'model', 'provider'] }), 'alice')).toContain('Name, model and provider changed')
        expect(changeText(change({ fields: ['name', 'model', 'provider', 'description'] }), 'alice')).toContain('Name, model and 2 more changed')
    })

    it('says every other action in words', () => {
        const said = (action: AgentChange['action'], target?: string) => changeText(change({ action, target }), undefined)
        expect(said('created')).toBe('Created by Steward, asked by alice')
        expect(said('deleted')).toBe('Deleted by Steward, asked by alice')
        expect(said('integration_added', 'SearXNG')).toBe('SearXNG added by Steward, asked by alice')
        expect(said('integration_edited', 'SearXNG')).toBe('SearXNG changed by Steward, asked by alice')
        expect(said('integration_removed', 'SearXNG')).toBe('SearXNG removed by Steward, asked by alice')
    })
})

describe('filterOptions', () => {
    it('joins the agents there are with those only the record knows', () => {
        const gone = change({ agent_id: 'test-1', agent_name: 'Test one', agent_exists: false })
        expect(filterOptions([{ agent_id: 'research', name: 'Research' }], [gone, change()], null)).toEqual([
            { value: '', label: 'All agents' },
            { value: 'research', label: 'Research' },
            { value: 'test-1', label: 'Test one (deleted)' },
        ])
    })

    it('keeps the agent the address asks for', () => {
        expect(filterOptions([], [], 'ledger')).toContainEqual({ value: 'ledger', label: 'ledger' })
    })
})
