import { renderToString } from 'react-dom/server'
import { describe, expect, it } from 'vitest'
import type { IntegrationItem, Kind } from '../../api/endpoints/integrations'
import { AddonForm } from './AddonForm'

const google: Kind = {
    id: 'google_workspace',
    family: 'addon',
    name: 'Google Workspace',
    description: 'Read and draft Gmail messages from a connected Google account',
    icon: 'google_workspace',
    oauth: true,
    fields: [
        { key: 'client_id', label: 'OAuth client id', type: 'string', required: true },
        { key: 'client_secret', label: 'OAuth client secret', type: 'secret', required: true },
        { key: 'refresh_token', label: 'Refresh token', type: 'secret', generated: true },
        { key: 'account', label: 'Connected account', type: 'string', generated: true },
        { key: 'gmail', label: 'Gmail: read and draft mail', type: 'bool', default: true },
        { key: 'calendar', label: 'Calendar: read events', type: 'bool', default: false },
        { key: 'drive', label: 'Drive, Docs and Sheets: read files', type: 'bool', default: false },
        { key: 'pubsub_pull', label: 'Pull a Pub/Sub subscription', type: 'bool', advanced: true, default: false },
        { key: 'allow_send', label: 'Allow sending mail (does nothing yet)', type: 'bool', advanced: true, default: false },
        { key: 'granted_scopes', label: 'Granted scopes', type: 'string_list', generated: true },
    ],
}

const item = (patch: Partial<IntegrationItem> = {}): IntegrationItem => ({
    id: 'i1',
    kind: 'google_workspace',
    family: 'addon',
    name: 'Google Workspace',
    enabled: true,
    can_edit: true,
    settings: {
        client_id: '123.apps.googleusercontent.com',
        client_secret: '••••••••',
        refresh_token: '••••••••',
        account: 'person@example.com',
        gmail: true,
        calendar: true,
        drive: false,
    },
    status: { state: 'needs_attention', reason: 'consent_required' },
    attention: 'consent_required',
    ...patch,
})

const draw = (props: Partial<Parameters<typeof AddonForm>[0]> = {}) =>
    renderToString(
        <AddonForm
            kind={google}
            mode="manage"
            item={item()}
            agentId="a1"
            onClose={() => {}}
            onSave={async () => {}}
            {...props}
        />
    ).replace(/<!-- -->/g, '')

describe('the OAuth addon form', () => {
    it('shows Connect, the account and the attention sentence', () => {
        const html = draw()
        expect(html).toContain('Connect</button>')
        expect(html).toContain('Connected account')
        expect(html).toContain('person@example.com')
        expect(html).toContain('Needs attention')
        expect(html).toContain('Google consent is needed for the services switched on; connect the account again.')
    })

    it('keeps generated values out of the fields and folds the advanced switches', () => {
        const html = draw()
        expect(html).toContain('Gmail: read and draft mail')
        expect(html).toContain('Calendar: read events')
        expect(html).toContain('Drive, Docs and Sheets: read files')
        expect(html).toContain('Optional checks')
        expect(html).toContain('OAuth client id')
        expect(html).toContain('OAuth client secret')
        expect(html).not.toContain('Refresh token')
        expect(html).not.toContain('Granted scopes')
        expect(html).not.toContain('Pull a Pub/Sub subscription')
        expect(html).not.toContain('Allow sending mail')
    })

    it('asks for a save before connecting on an install form', () => {
        const html = draw({ mode: 'install', item: undefined, agentId: undefined })
        expect(html).toContain('Save the addon first, then press Connect on its card to sign in.')
        expect(html).not.toContain('Connect</button>')
    })

    it('shows no Connect action for a kind without oauth', () => {
        const office: Kind = {
            id: 'office',
            family: 'addon',
            name: 'Office',
            description: 'Read and write office files',
            icon: 'office',
            fields: [],
        }
        const html = draw({ kind: office, item: item({ kind: 'office', attention: null, status: { state: 'running' } }) })
        expect(html).not.toContain('Connect</button>')
        expect(html).not.toContain('Connected account')
    })
})
