import { expect, it } from 'vitest'
import { settingsPageOf } from './settingsPage'

it('keeps Providers lit on a collection', () => {
    expect(settingsPageOf('/settings')).toBe('profile')
    expect(settingsPageOf('/settings/roles/r1')).toBe('roles')
    expect(settingsPageOf('/settings/collections/new')).toBe('providers')
})
