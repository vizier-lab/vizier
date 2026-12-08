import { describe, expect, it } from 'vitest'
import { browserSwitchedOn, setBrowserAddon } from '../clientTools/browser'

describe('who is offered the browser', () => {
    it('is an agent with the addon switched on', () => {
        setBrowserAddon('seer', [{ kind: 'web_browser', enabled: true }])
        expect(browserSwitchedOn('seer')).toBe(true)
        setBrowserAddon('seer', [{ kind: 'web_browser', enabled: false }])
        expect(browserSwitchedOn('seer')).toBe(false)
        setBrowserAddon('seer', [{ kind: 'web_browser', enabled: true }])
        setBrowserAddon('seer', [{ kind: 'office', enabled: true }])
        expect(browserSwitchedOn('seer')).toBe(false)
    })
})
