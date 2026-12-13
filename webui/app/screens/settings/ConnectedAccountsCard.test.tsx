import { describe, expect, it } from 'vitest'
import type { Connections } from '../../api/endpoints/connections'
import { listedPlatforms } from './ConnectedAccountsCard'

const none: Connections = { events: [], links: [], unverified: [] }

describe('connected accounts by build', () => {
    it('lists every platform when the build has them all, or did not say', () => {
        expect(listedPlatforms(none, null)).toEqual(['discord', 'telegram', 'whatsapp'])
        expect(listedPlatforms(none, ['channel/discord', 'channel/telegram', 'channel/whatsapp'])).toEqual(['discord', 'telegram', 'whatsapp'])
    })

    it('leaves out a platform the build lacks', () => {
        expect(listedPlatforms(none, ['channel/telegram'])).toEqual(['telegram'])
    })

    it('keeps one that still holds an account, so it can be unlinked', () => {
        const linked: Connections = {
            ...none,
            links: [{ platform: 'discord', platform_user_id: '1', linked_at: '2026-12-01T00:00:00Z' }],
            unverified: [{ platform: 'whatsapp', platform_user_id: '2' }],
        }
        expect(listedPlatforms(linked, ['channel/telegram'])).toEqual(['discord', 'telegram', 'whatsapp'])
    })
})
