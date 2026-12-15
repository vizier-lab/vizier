import { describe, expect, it } from 'vitest'
import { NO_PLATFORMS_MESSAGE, builtPlatforms, channelRows } from './integrations-channels'

describe('channel platforms by build', () => {
    it('offers every platform when the build has them all, or did not say', () => {
        expect(builtPlatforms(null).map((p) => p.value)).toEqual(['discord', 'telegram', 'whatsapp'])
    })

    it('offers only the platforms the build has', () => {
        expect(builtPlatforms(['channel/telegram', 'addon/docker']).map((p) => p.value)).toEqual(['telegram'])
        expect(builtPlatforms([])).toEqual([])
    })
})

const connection = (kind: string) => ({ id: `${kind}-1`, kind, family: 'channel' as const, name: kind, enabled: true, settings: {}, status: { state: 'running' as const }, can_edit: true })

describe('the channel rows', () => {
    it('shows every platform the build has, in one order, connected or not', () => {
        const rows = channelRows(builtPlatforms(null), [connection('telegram')])
        expect(rows.map((r) => [r.kind, !!r.item])).toEqual([
            ['discord', false],
            ['telegram', true],
            ['whatsapp', false],
        ])
    })

    it('keeps a connection to a platform this build lacks', () => {
        expect(channelRows(builtPlatforms(['channel/telegram']), [connection('discord')]).map((r) => r.kind)).toEqual(['discord', 'telegram'])
    })

    it('says why there is nothing to add in a build without any', () => {
        expect(channelRows(builtPlatforms([]), [])).toEqual([])
        expect(NO_PLATFORMS_MESSAGE).toBe('This server was built without Discord, Telegram and WhatsApp. The agent still talks in the WebUI.')
    })
})
