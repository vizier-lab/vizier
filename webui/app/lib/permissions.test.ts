import { describe, expect, it } from 'vitest'
import { groupsFor, permissionCount } from './permissions'

describe('groupsFor', () => {
    it('keeps only what the server offers and puts the unknown last', () => {
        const groups = groupsFor(['agents:view_all', 'agents:create', 'brand:new'])
        expect(groups.map((g) => g.title)).toEqual(['Admin', 'Basics', 'Other'])
        expect(groups[2].items[0]).toEqual({ permission: 'brand:new', label: 'brand:new' })
    })

    it('groups the fifteen permissions as Admin, Basics and Feature limits', () => {
        const all = [
            'users:manage', 'roles:manage', 'settings:providers', 'agents:view_all', 'agents:manage_all',
            'agents:create', 'settings:api_keys', 'settings:password',
            'agents:secrets', 'agents:integrations', 'agents:functions', 'agents:public_webhooks', 'agents:shell', 'agents:model_override', 'agents:share_conversations',
        ]
        const groups = groupsFor(all)
        expect(groups.map((g) => [g.title, g.items.length])).toEqual([['Admin', 5], ['Basics', 3], ['Feature limits', 7]])
    })
})

describe('permissionCount', () => {
    it('words a count', () => {
        expect(permissionCount(4, 15)).toBe('4 permissions')
        expect(permissionCount(1, 15)).toBe('1 permission')
        expect(permissionCount(15, 15)).toBe('all permissions')
    })
})
