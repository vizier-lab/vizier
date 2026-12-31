import { describe, expect, it } from 'vitest'
import { faceProfiles } from './faces'

describe('faceProfiles', () => {
    it('lists the agents that chose a profile', () => {
        const map = faceProfiles([
            { agent_id: 'ledger', profile: { color: 'green' } },
            { agent_id: 'nancy' },
            { agent_id: 'oz', profile: null },
        ])
        expect([...map.keys()]).toEqual(['ledger'])
    })

    it('keeps the color of an agent with a picture, for its name and marks', () => {
        const pictured = { agent_id: 'ledger', profile: { color: 'green' as const }, avatar_url: 'file://pic' }
        expect(faceProfiles([pictured]).get('ledger')).toEqual({ color: 'green' })
    })
})
