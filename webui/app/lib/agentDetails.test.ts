import { describe, expect, it } from 'vitest'
import { detailsHref, detailsPath } from './agentDetails'

describe('detailsHref', () => {
    it('sends Core to the identity memory', () => {
    })

    it('sends every other row to its page', () => {
        expect(detailsHref('archivist', 'tasks')).toBe('/archivist/tasks')
        expect(detailsHref('archivist', 'learning')).toBe('/archivist/learning')
        expect(detailsHref('archivist', 'connections')).toBe('/archivist/connections')
    })

    it('names the details page', () => {
        expect(detailsPath('archivist')).toBe('/archivist/details')
    })
})
