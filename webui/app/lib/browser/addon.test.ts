import { describe, expect, it } from 'vitest'
import { setAddons } from '../clientTools/addons'
import { browserSwitchedOn } from '../clientTools/browser'

describe('who is offered the browser', () => {
    it('is an agent with the addon switched on', () => {
        setAddons('seer', [{ kind: 'web_browser', enabled: true }])
        expect(browserSwitchedOn('seer')).toBe(true)
        setAddons('seer', [{ kind: 'web_browser', enabled: false }])
        expect(browserSwitchedOn('seer')).toBe(false)
        setAddons('seer', [{ kind: 'web_browser', enabled: true }])
        setAddons('seer', [{ kind: 'office', enabled: true }])
        expect(browserSwitchedOn('seer')).toBe(false)
    })
})
