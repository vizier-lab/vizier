import { describe, expect, it } from 'vitest'
import { BROWSER_CATEGORY } from './browser'
import { COMPUTER_CATEGORY } from './computer'

describe('the browser and the shared screen', () => {
    it.each([BROWSER_CATEGORY, COMPUTER_CATEGORY])('$name says which comes first, within what the server takes', ({ description }) => {
        expect(new TextEncoder().encode(description).length).toBeLessThanOrEqual(512)
        expect(description).toMatch(/When they share .* (first|start with computer_look)/)
    })
})
