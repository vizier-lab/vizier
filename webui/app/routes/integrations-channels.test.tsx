import { describe, expect, it } from 'vitest'
import { NO_PLATFORMS_MESSAGE, builtPlatforms, noChannelsMessage } from './integrations-channels'

describe('channel platforms by build', () => {
    it('offers every platform when the build has them all, or did not say', () => {
        expect(builtPlatforms(null).map((p) => p.value)).toEqual(['discord', 'telegram', 'whatsapp'])
    })

    it('offers only the platforms the build has', () => {
        expect(builtPlatforms(['channel/telegram', 'addon/docker']).map((p) => p.value)).toEqual(['telegram'])
        expect(builtPlatforms([])).toEqual([])
    })
})

describe('the empty channels page', () => {
    it('names every platform in a full build', () => {
        expect(noChannelsMessage(builtPlatforms(null))).toBe('Connect a Discord or Telegram bot, or a WhatsApp number, to chat with this agent there.')
    })

    it('names only the platforms the build has', () => {
        expect(noChannelsMessage(builtPlatforms(['channel/telegram']))).toBe('Connect a Telegram bot to chat with this agent there.')
        expect(noChannelsMessage(builtPlatforms(['channel/whatsapp']))).toBe('Connect a WhatsApp number to chat with this agent there.')
        expect(noChannelsMessage(builtPlatforms(['channel/discord', 'channel/whatsapp']))).toBe(
            'Connect a Discord bot, or a WhatsApp number, to chat with this agent there.'
        )
    })

    it('says why there is nothing to add in a build without any', () => {
        expect(NO_PLATFORMS_MESSAGE).toBe('This server was built without Discord, Telegram and WhatsApp. The agent still talks in the WebUI.')
    })
})
