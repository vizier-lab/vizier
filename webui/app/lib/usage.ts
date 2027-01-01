import type { Activity, Breakdown, DailyUsage, MediaCall, PriceAlternative, PriceSource, SourceSummary, Units, UsageKind } from '../api/endpoints/usage'
import { abbreviate, cost, count } from './format'

export const ACTIVITY_LABEL: Record<Activity, string> = {
    chat: 'Chat',
    project: 'Projects (removed)',
    background: 'Background',
    scheduled: 'Scheduled',
    dreams: 'Dreams',
    compaction: 'Compaction',
    vision: 'Vision',
    other: 'Other',
    consultation: 'Consultations',
    indexing: 'Indexing',
    app: 'Apps',
    reflection: 'Reflection',
    action_review: 'Action review',
}

export const KIND_LABEL: Record<UsageKind, string> = {
    text: 'Text',
    image: 'Images',
    speech: 'Speech',
    transcription: 'Transcription',
    embedding: 'Embeddings',
}

/** "2.5 h", "4 min", "38 s": a length of audio. */
export function audioLength(seconds: number): string {
    if (seconds >= 3600) return `${(seconds / 3600).toFixed(1).replace(/\.0$/, '')} h`
    if (seconds >= 60) return `${Math.round(seconds / 60)} min`
    return `${Math.round(seconds * 10) / 10} s`
}

/** A media amount in its own words: "233 images", "140k chars · 2.5 h audio", "41M tokens". */
export function formatUnits(units?: Units | null): string | undefined {
    if (!units) return undefined
    const parts: string[] = []
    if (units.images != null) parts.push(`${count(units.images)} image${units.images === 1 ? '' : 's'}`)
    if (units.characters != null) parts.push(`${abbreviate(units.characters)} chars`)
    if (units.audio_seconds != null) parts.push(`${audioLength(units.audio_seconds)} audio`)
    if (units.tokens != null) parts.push(`${abbreviate(units.tokens)} embedding tokens`)
    return parts.length ? parts.join(' · ') : undefined
}

/** What a price note can say about a row besides its source. */
export interface PriceContext {
    borrowedFrom?: string | null
    alternatives?: PriceAlternative[]
    sources?: SourceSummary[]
}

/** A source's display name from the report, or its id. */
export function sourceName(id: string, sources?: SourceSummary[]): string {
    return sources?.find((s) => s.id === id)?.name ?? id
}

/** Whether a figure is free by rule (a local model, a subscription), shown as "free". */
export function isFree(source?: PriceSource): boolean {
    return source === 'local' || source === 'subscription'
}

/**
 * Where a price came from, as the line under a model row: a rule's own
 * words, or the source's name, then what the first disagreeing source says.
 */
export function priceNote(source?: PriceSource, ctx: PriceContext = {}): string | undefined {
    let note: string | undefined
    if (source === 'local') note = 'free · local'
    else if (source === 'subscription') note = 'included · subscription'
    else if (source === 'borrowed') note = ctx.borrowedFrom ? `estimate · borrowed from ${ctx.borrowedFrom}` : 'estimate · borrowed'
    else if (source === 'none') note = 'unpriced'
    else if (source === 'inference_profile') note = 'inference profile price'
    else if (source === 'curated') note = "estimated from Vizier's price table"
    else if (source) note = sourceName(source, ctx.sources)
    const first = ctx.alternatives?.[0]
    if (note && first) note += ` · ${sourceName(first.source, ctx.sources)} says ${cost(first.cost_usd)}`
    return note
}

/** Every disagreeing source, for a row's tooltip. */
export function alternativesTitle(alternatives?: PriceAlternative[], sources?: SourceSummary[]): string | undefined {
    if (!alternatives?.length) return undefined
    return alternatives.map((a) => `${sourceName(a.source, sources)}: ${cost(a.cost_usd)}`).join('\n')
}

/** One line for a chat step's media call: "openai / gpt-image-1 · 1 image (1024x1024) · ~$0.17". */
export function mediaCallLine(call: MediaCall): string {
    const amount = formatUnits(call.units)
    const variant = call.variant ? ` (${call.variant})` : ''
    const price =
        call.local || call.price_source === 'local'
            ? 'free · local'
            : call.price_source === 'subscription'
              ? 'included · subscription'
              : call.cost_usd != null
                ? cost(call.cost_usd)
                : 'unpriced'
    return [`${call.provider} / ${call.model}`, amount ? `${amount}${variant}` : KIND_LABEL[call.kind], price].join(' · ')
}

/** Unpriced media amounts, in their own words, for the "not in the estimate" note. */
export function unpricedMedia(units?: Partial<Record<UsageKind, Units>>): string | undefined {
    if (!units) return undefined
    const parts = Object.values(units).map(formatUnits).filter((p): p is string => !!p)
    return parts.length ? parts.join(', ') : undefined
}

/** What a report is broken down by, and what is counted. */
export type Dimension = 'activity' | 'kind' | 'channel' | 'model'
export type Measure = 'cost' | 'tokens'

export const amountOf = (r: { cost_usd?: number | null; tokens: number }, measure: Measure): number => (measure === 'cost' ? (r.cost_usd ?? 0) : r.tokens)

/** A row's name: an activity or a kind of call in a person's words, anything else as it is labelled. */
export function partName(by: Dimension, key: string, label = key): string {
    const names: Record<string, string> = by === 'activity' ? ACTIVITY_LABEL : by === 'kind' ? KIND_LABEL : {}
    return names[key] ?? label
}

/** The `[start, end)` of the last 7 or 30 days. */
export function rangeDates(range: '7' | '30', now: Date): { start: Date; end: Date } {
    return { start: new Date(now.getTime() - Number(range) * 86_400_000), end: now }
}

/** One bar a day. With `pick`, also how much of the day was that one activity or kind of call. */
export function dailyBars(daily: DailyUsage[], measure: Measure, pick?: { by: Dimension; key: string }): { day: string; value: number; part?: number }[] {
    return daily.map((d) => {
        const cells = (pick?.by === 'kind' ? d.by_kind : d.by_activity) as Record<string, { cost_usd?: number | null; tokens: number }> | undefined
        const picked = pick && cells?.[pick.key]
        return {
            day: new Date(`${d.date}T00:00:00`).toLocaleDateString('en-US', { weekday: 'short', month: 'short', day: 'numeric' }),
            value: Object.values(d.by_activity).reduce((n, c) => n + amountOf(c, measure), 0),
            ...(pick && { part: picked ? amountOf(picked, measure) : 0 }),
        }
    })
}

/** A row's share of the whole, 0–1. */
export function shareOf(rows: Breakdown[], row: Breakdown, measure: Measure): number {
    const total = rows.reduce((n, r) => n + amountOf(r, measure), 0)
    return total > 0 ? amountOf(row, measure) / total : 0
}

/** "About 12% less than the 30 days before.", or nothing without an earlier figure. */
export function versusPrevious(now: number, before: number | null | undefined, days: string): string | undefined {
    if (!before) return undefined
    const change = (now - before) / before
    const than = `the ${days} days before`
    if (Math.abs(change) < 0.015) return `About the same as ${than}.`
    if (change >= 1) return `About ${Math.round(change + 1)} times ${than}.`
    return `About ${Math.round(Math.abs(change) * 100)}% ${change > 0 ? 'more' : 'less'} than ${than}.`
}
