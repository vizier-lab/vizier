import { expect, it } from 'vitest'
import { bundleMapHref, chatFrom, docFrom, mapFrom } from './memoryTree'

it('takes a document opened from its bundle’s map back to that map, and nowhere else', () => {
    const map = bundleMapHref('oz', 'travel notes')
    const from = new URL(docFrom('oz', 'travel notes', 'plans/rome.md', map), 'http://x').searchParams.get('from')
    expect(mapFrom('oz', 'travel notes', from)).toBe('/oz/memory/travel%20notes?view=map')
    expect(chatFrom('oz', from)).toBeNull()
    expect(mapFrom('oz', 'work', from)).toBeNull()
    expect(mapFrom('oz', 'work', 'https://example.com')).toBeNull()
})
