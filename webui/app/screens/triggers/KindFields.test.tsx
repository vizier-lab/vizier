import { renderToString } from 'react-dom/server'
import { describe, expect, it } from 'vitest'
import type { KindField } from '../../api/endpoints/triggers'
import { fieldValues, settingsFrom } from '../../lib/triggers'
import { KindFields } from './KindFields'

const fields: KindField[] = [
    { key: 'label_ids', label: 'Labels to watch', type: 'string_list', default: ['INBOX'] as never },
    { key: 'query', label: 'Gmail query filter', type: 'string', default: '' as never },
    { key: 'include_body', label: 'Include the body (capped at 8 KiB)', type: 'bool', default: false as never },
    { key: 'mark_read', label: 'Mark messages read (not available in this version)', type: 'bool', default: false as never },
    { key: 'delivery', label: 'Delivery', type: 'select', options: ['auto', 'push', 'pull', 'poll'], default: 'auto' as never },
    { key: 'pubsub_topic', label: 'Pub/Sub topic', type: 'string', advanced: true },
    { key: 'subscription', label: 'Pub/Sub subscription', type: 'string', advanced: true },
    { key: 'push_audience', label: 'Push audience', type: 'string', advanced: true },
    { key: 'push_service_account', label: 'Push service account', type: 'string', advanced: true },
    { key: 'poll_interval_secs', label: 'Seconds between polls', type: 'number', default: 300 as never, advanced: true },
]

describe('the Gmail trigger settings form', () => {
    it('draws the basic fields from the listing and folds the Pub/Sub ones', () => {
        const values = fieldValues(fields)
        expect(values).toMatchObject({ label_ids: 'INBOX', delivery: 'auto', include_body: false, mark_read: false })
        const html = renderToString(<KindFields fields={fields} values={values} onChange={() => {}} />).replace(/<!-- -->/g, '')
        expect(html).toContain('Labels to watch')
        expect(html).toContain('INBOX')
        expect(html).toContain('Gmail query filter')
        expect(html).toContain('Include the body (capped at 8 KiB)')
        expect(html).toContain('Mark messages read (not available in this version)')
        expect(html).toContain('Delivery')
        expect(html).toContain('Optional checks')
        expect(html).not.toContain('Pub/Sub topic')
        expect(html).not.toContain('Seconds between polls')
    })

    it('round-trips the Gmail settings as the server reads them', () => {
        const saved = { label_ids: ['INBOX', 'Label_1'], delivery: 'auto', query: 'from:acme' }
        const values = { ...fieldValues(fields, saved), query: 'from:acme', include_body: true, delivery: 'poll', poll_interval_secs: '120' }
        expect(settingsFrom(fields, values, saved)).toEqual({
            label_ids: ['INBOX', 'Label_1'],
            query: 'from:acme',
            include_body: true,
            mark_read: false,
            delivery: 'poll',
            poll_interval_secs: 120,
        })
    })
})
