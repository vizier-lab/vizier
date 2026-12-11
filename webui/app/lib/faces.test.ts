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

    it('leaves out an agent with a picture, so its name takes no color', () => {
        expect(faceProfiles([{ agent_id: 'ledger', profile: { color: 'green' }, avatar_url: 'file://pic' }]).size).toBe(0)
    })
})
