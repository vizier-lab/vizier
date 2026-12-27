import { renderToStaticMarkup } from 'react-dom/server'
import { describe, expect, it } from 'vitest'
import type { IntegrationItem, Kind, PolicyNote } from '../../api/endpoints/integrations'
import { AddonForm } from './AddonForm'

const kind = {
    id: 'brave_search',
    name: 'Brave Search',
    description: 'Search the web',
    fields: [
        { key: 'api_key', label: 'API key', type: 'secret', required: true },
        { key: 'url', label: 'Address', type: 'string' },
        { key: 'count', label: 'Results per search', type: 'number', default: 5 },
    ],
} as Kind

const form = (policy?: PolicyNote) => {
    const item = { id: 'policy:brave_search', kind: 'brave_search', name: 'Brave Search', enabled: true, settings: {}, can_edit: true, policy } as unknown as IntegrationItem
    return renderToStaticMarkup(<AddonForm kind={kind} mode="manage" item={item} onSave={async () => {}} />)
}

describe('an addon an administrator set up', () => {
    const policy: PolicyNote = { availability: 'default', locked: ['api_key', 'url'], defaults: ['count'], values: { url: 'https://search.example.com', count: 10 }, turned_off_here: false }

    it('says whose a locked setting is, and gives it no field', () => {
        const html = form(policy)
        expect(html.match(/Managed by your administrator/g)).toHaveLength(2)
        expect(html).toContain('https://search.example.com')
        expect(html).not.toContain('type="password"')
    })

    it('fills in what was suggested, for the owner to change', () => {
        expect(form(policy)).toMatch(/<input[^>]*value="10"/)
    })

    it('can be saved without the key that isn’t the owner’s to give', () => {
        expect(form(policy)).not.toMatch(/<button[^>]*type="submit"[^>]* disabled=""/)
        expect(form()).toMatch(/<button[^>]* disabled=""/)
    })
})
