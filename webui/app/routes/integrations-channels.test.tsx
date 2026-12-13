import { describe, expect, it } from 'vitest'
import { builtPlatforms } from './integrations-channels'

describe('channel platforms by build', () => {
    it('offers every platform when the build has them all, or did not say', () => {
        expect(builtPlatforms(null).map((p) => p.value)).toEqual(['discord', 'telegram', 'whatsapp'])
    })

    it('offers only the platforms the build has', () => {
        expect(builtPlatforms(['channel/telegram', 'addon/docker']).map((p) => p.value)).toEqual(['telegram'])
        expect(builtPlatforms([])).toEqual([])
    })
})
