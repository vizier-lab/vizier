import { expect, it } from 'vitest'
import { usedBy, usesOf } from './secretUses'

it('says which connections use a secret, and what deleting it stops', () => {
    expect(usedBy([])).toBe('Not used')
    const own = [{ id: '1', kind: 'mcp', name: 'linear' }, { id: '2', kind: 'discord', name: 'Bot' }]
    expect(usedBy(own)).toBe('Used by linear, Bot')
    expect(usesOf(own)).toEqual(['linear', 'Bot'])
    const servers = [{ id: '1', kind: 'mcp', name: 'github', agents: 3 }, { id: '2', kind: 'mcp', name: 'docs', agents: 1 }, { id: '3', kind: 'mcp', name: 'new', agents: 0 }]
    expect(usesOf(servers)).toEqual(['github, 3 agents', 'docs, 1 agent', 'new, 0 agents'])
})
