import { describe, expect, it } from 'vitest'
import type { KindField, Trigger } from '../api/endpoints/triggers'
import { byLastFired, fieldValues, holdSecret, intervalText, latest, outcome, settingsFrom, takeSecret } from './triggers'

const now = Date.parse('2026-01-02T12:00:00Z')
const trigger = (patch: Partial<Trigger> = {}): Trigger => ({
    id: 'trg', agent_id: 'a', slug: 'ci', kind: 'webhook', title: 'CI failures', instruction: 'Tell me',
    settings: {}, requester: { user: 'admin' }, is_active: true, overlap: 'wait',
    hourly_limit: 20, cooldown_secs: 0, triage: null, summary_hours: 5,
    created_at: '2026-01-01T00:00:00Z', runs_last_hour: 0, needs_person: false, ...patch,
})
const health = { failures: 0, last_check_at: '2026-01-02T11:59:00Z' }
const run = { id: 1, started_at: '2026-01-02T11:48:00Z', state: 'answered' as const }

describe('the list', () => {
    it('says what most needs saying about a trigger', () => {
        expect(latest(trigger({ awaiting_approval: true, latest_run: run }), now).label).toBe('Waiting for approval')
        expect(latest(trigger({ monitor: { failures: 10, failed_at: 'x' } }), now)).toMatchObject({ state: 'failed', detail: '10 failed checks' })
        expect(latest(trigger({ needs_attention: 'its triage model is not available' }), now).state).toBe('retrying')
        expect(latest(trigger({ monitor: { ...health, failures: 1, last_error: 'boom' }, latest_run: run }), now).label).toBe('Check failing')
        expect(latest(trigger({ monitor: { ...health, last_error: 'not running' } }), now).label).toBe('Check waiting')
        expect(latest(trigger({ latest_run: run }), now).label).toBe('Answered')
        expect(latest(trigger({ latest_run: { ...run, quiet_note: 'all green' } }), now).label).toBe('Nothing to report')
        expect(latest(trigger({ monitor: health }), now).label).toBe('Quiet')
        expect(latest(trigger({ is_active: false }), now).label).toBe('Paused')
    })

    it('puts what fired last first, and the rest by name', () => {
        const all = [trigger({ title: 'Disk' }), trigger({ title: 'CI' }), trigger({ title: 'Z', last_fired_at: run.started_at })]
        expect(byLastFired(all).map((t) => t.title)).toEqual(['Z', 'CI', 'Disk'])
    })

    it('says how often a monitor checks', () => {
        expect([600, 60, 3600, 7200, 90].map(intervalText)).toEqual(['every 10 minutes', 'every minute', 'every hour', 'every 2 hours', 'every 90 seconds'])
    })

    it('counts collapsed drops on their badge', () => {
        expect(outcome({ status: 'dropped', count: 14 })).toEqual({ label: 'Dropped ×14', tone: 'retrying' })
        expect(outcome({ status: 'handled', count: 1 }).label).toBe('Handled')
    })
})

describe('the settings form', () => {
    const fields: KindField[] = [
        { key: 'token', label: 'Secret', type: 'secret', generated: true },
        { key: 'signing_secret', label: 'Signing secret', type: 'secret' },
        { key: 'filter', label: 'Filter', type: 'string_list' },
        { key: 'interval_secs', label: 'Seconds', type: 'number', default: 60 as never },
        { key: 'script', label: 'Script', type: 'code' },
    ]

    it('never shows a secret and sends lists and numbers as such', () => {
        const saved = { token: '••••1234', signing_secret: '••••abcd', filter: ['a=1', 'b=2'], extra: 1 }
        const values = fieldValues(fields, saved)
        expect(values).toEqual({ signing_secret: '', filter: 'a=1\nb=2', interval_secs: '60', script: '' })
        expect(settingsFrom(fields, { ...values, script: '  x = 1' }, saved)).toEqual({
            filter: ['a=1', 'b=2'], script: '  x = 1', extra: 1,
        })
        expect(settingsFrom(fields, { ...values, interval_secs: '90' }, saved)).toMatchObject({ interval_secs: 90 })
        // A saved value stays even when it equals the default.
        expect(settingsFrom(fields, values, { interval_secs: 60 })).toMatchObject({ interval_secs: 60 })
        expect(settingsFrom(fields, { ...values, signing_secret: 'new', filter: '' }, saved)).toMatchObject({ signing_secret: 'new' })
        expect(settingsFrom(fields, { ...values, filter: ' ' }, saved)).not.toHaveProperty('filter')
    })
})

describe('a secret shown once', () => {
    it('is handed over once, to its own page', () => {
        holdSecret('a', 'ci', 's3cret')
        expect(takeSecret('a', 'other')).toBeNull()
        expect(takeSecret('a', 'ci')).toBe('s3cret')
        expect(takeSecret('a', 'ci')).toBeNull()
    })
})
