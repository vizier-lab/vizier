import { expect, it } from 'vitest'
import { ACTIVITY_LABEL, alternativesTitle, audioLength, dailyBars, formatUnits, isFree, mediaCallLine, partName, priceNote, rangeDates, shareOf, unpricedMedia, versusPrevious } from './usage'

it('says a media amount in its own unit', () => {
    expect(formatUnits({ images: 233 })).toBe('233 images')
    expect(formatUnits({ images: 1 })).toBe('1 image')
    expect(formatUnits({ characters: 140_200, audio_seconds: 9000 })).toBe('140.2k chars · 2.5 h audio')
    expect(formatUnits({ audio_seconds: 38 })).toBe('38 s audio')
    expect(formatUnits({ tokens: 41_000_000 })).toBe('41M embedding tokens')
    expect(formatUnits(null)).toBeUndefined()
    expect(formatUnits({})).toBeUndefined()
    expect(audioLength(240)).toBe('4 min')
    expect(audioLength(3600)).toBe('1 h')
})

it('labels a price by where it came from', () => {
    expect(priceNote('local')).toBe('free · local')
    expect(priceNote('curated')).toMatch(/price table/)
    expect(priceNote(undefined)).toBeUndefined()
    expect(unpricedMedia({ image: { images: 12 }, transcription: { audio_seconds: 60 } })).toBe('12 images, 1 min audio')
})

it('labels every source and rule the mockup names (spec 068)', () => {
    const sources = [
        { id: 'models_dev', name: 'models.dev', fetched_at: '' },
        { id: 'venice', name: 'Venice', fetched_at: '' },
        { id: 'openrouter', name: 'OpenRouter', fetched_at: '' },
    ]
    expect(priceNote('subscription')).toBe('included · subscription')
    expect(priceNote('borrowed', { borrowedFrom: 'anthropic' })).toBe('estimate · borrowed from anthropic')
    expect(priceNote('inference_profile')).toBe('inference profile price')
    expect(priceNote('models_dev', { sources })).toBe('models.dev')
    expect(priceNote('venice', { sources })).toBe('Venice')
    expect(priceNote('someday_source')).toBe('someday_source')
    const alternatives = [{ source: 'models_dev', cost_usd: 0.02 }, { source: 'curated', cost_usd: 0.03 }]
    expect(priceNote('openrouter', { sources, alternatives })).toBe('OpenRouter · models.dev says ~$0.02')
    expect(alternativesTitle(alternatives, sources)).toBe('models.dev: ~$0.02\ncurated: ~$0.03')
    expect(alternativesTitle([], sources)).toBeUndefined()
    expect(isFree('local') && isFree('subscription') && !isFree('borrowed')).toBe(true)
})

it('writes one line per media call on a step', () => {
    const call = { kind: 'image', provider: 'openai', model: 'gpt-image-1-mini', variant: '1024x1024', units: { images: 1 }, measured: true, local: false, cost_usd: 0.17, price_source: 'curated', at: '' } as const
    expect(mediaCallLine(call)).toBe('openai / gpt-image-1-mini · 1 image (1024x1024) · ~$0.17')
    expect(mediaCallLine({ ...call, local: true, cost_usd: 0, price_source: 'local' })).toMatch(/free · local$/)
    expect(mediaCallLine({ ...call, cost_usd: null, price_source: 'none' })).toMatch(/unpriced$/)
    expect(mediaCallLine({ ...call, cost_usd: 0, price_source: 'subscription' })).toMatch(/included · subscription$/)
})

it('takes the last 7 or 30 days, or what was picked', () => {
    const now = new Date('2026-10-23T12:00:00Z')
    expect(rangeDates('7', now).start.toISOString()).toBe('2026-10-16T12:00:00.000Z')
    expect(rangeDates('30', now).start.toISOString()).toBe('2026-09-23T12:00:00.000Z')
})

it('adds a day up, and picks one part of it out', () => {
    const day = { date: '2026-10-20', by_activity: { chat: { calls: 1, tokens: 10, cost_usd: 0.5 }, vision: { calls: 1, tokens: 1, cost_usd: null } }, by_kind: { image: { calls: 1, tokens: 1, cost_usd: 0.25 } } }
    expect(dailyBars([day], 'cost')).toEqual([{ day: 'Tue, Oct 20', value: 0.5 }])
    expect(dailyBars([day], 'tokens', { by: 'activity', key: 'chat' })[0]).toMatchObject({ value: 11, part: 10 })
    expect(dailyBars([day], 'cost', { by: 'kind', key: 'image' })[0].part).toBe(0.25)
    // A day without any of it still draws its bar.
    expect(dailyBars([day], 'cost', { by: 'activity', key: 'dreams' })[0]).toMatchObject({ value: 0.5, part: 0 })
})

it('names what a report is broken down by', () => {
    expect(partName('activity', 'scheduled')).toBe('Scheduled')
    expect(partName('kind', 'image')).toBe('Images')
    expect(partName('channel', 'discord/1', '#general')).toBe('#general')
})

it('shares and comparisons', () => {
    const rows = [{ key: 'a', label: 'a', tokens: 30, calls: 1, cost_usd: 3 }, { key: 'b', label: 'b', tokens: 10, calls: 1, cost_usd: 1 }]
    expect(shareOf(rows, rows[0], 'cost')).toBeCloseTo(0.75)
    expect(shareOf(rows, rows[1], 'tokens')).toBeCloseTo(0.25)
    expect(versusPrevious(112, 100, '30')).toBe('About 12% more than the 30 days before.')
    expect(versusPrevious(50, 100, '7')).toBe('About 50% less than the 7 days before.')
    expect(versusPrevious(101, 100, '30')).toBe('About the same as the 30 days before.')
    expect(versusPrevious(310, 100, '30')).toBe('About 3 times the 30 days before.')
    expect(versusPrevious(5, 0, '30')).toBeUndefined()
})

it('names learning from chats apart from chats and dreams', () => {
    expect([ACTIVITY_LABEL.reflection, ACTIVITY_LABEL.chat, ACTIVITY_LABEL.dreams]).toEqual(['Reflection', 'Chat', 'Dreams'])
})
