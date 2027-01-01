// Small, pure readers over history entries and requests for the chat screens.

import type {
    ChatMessage,
    RouteReason,
    VizierAttachment,
    VizierRequestContent,
    VizierResponseContent,
    VizierResponseStats,
} from '../api/frames'
import { abbreviate, cost as formatCost, count, duration } from './format'
import { asTyped } from './hostSkills'
import { estimateCost, type Price } from './prices'
import { zoned } from './timezone'

/** What a person typed (or a stand-in for what they did), for their bubble. */
export function requestText(content: VizierRequestContent): string {
    if ('chat' in content) return asTyped(content.chat)
    if ('client_event' in content) return content.client_event.text
    if ('question_answer' in content) return content.question_answer.text ?? ''
    if ('woken' in content) return content.woken
    if ('app_scheduled' in content) return content.app_scheduled.instruction
    if ('audio_chat' in content) return content.audio_chat[1] ?? ''
    if ('silent_read' in content) return content.silent_read
    if ('prompt' in content) return content.prompt
    if ('unattended' in content) return content.unattended
    if ('subagent_task' in content) return content.subagent_task.text
    if ('subagent_reply' in content) return content.subagent_reply.text
    if ('command' in content) return `/${content.command}`
    return ''
}

/** A voice message: the audio is the request's own content, not one of its `attachments`. */
export function isAudioRequest(
    content: VizierRequestContent
): content is Extract<VizierRequestContent, { audio_chat: unknown }> {
    return 'audio_chat' in content
}

/**
 * Everything a request carries to draw, the voice message included.
 */
export function requestAttachments(
    content: VizierRequestContent,
    attachments: VizierAttachment[] | undefined
): VizierAttachment[] {
    return isAudioRequest(content) ? [content.audio_chat[0], ...(attachments ?? [])] : (attachments ?? [])
}

/**
 * The voice message a person sent: its recording and the words heard in it. Nothing else in the
 * message has words: a file uploaded alongside a voice message is a file, not a transcript.
 */
export function requestSpoken(content: VizierRequestContent): Spoken | null {
    if (!isAudioRequest(content)) return null
    return { attachment: content.audio_chat[0], transcript: content.audio_chat[1] }
}

/** A pre-058 background job report, read from old history only (#82). */
export const isBackgroundReport = (c: VizierRequestContent): c is Extract<VizierRequestContent, { background_report: unknown }> =>
    'background_report' in c

/** Finished detached scripts, delivered to the agent. */
export const isDetachedDelivery = (c: VizierRequestContent): c is Extract<VizierRequestContent, { detached_delivery: string }> =>
    'detached_delivery' in c

export function replyText(content: VizierResponseContent): string | null {
    if (typeof content !== 'object' || content === null) return null
    if ('message' in content) return content.message.content
    if ('audio_reply' in content) return content.audio_reply[1]
    return null
}

/**
 * What was spoken: the recording and the words in it. A transcript belongs to one recording,
 * never to a whole message: a file the agent attached carries no words of its own, so the
 * reply it wrote is not read back to it as one.
 */
export interface Spoken {
    /** The recording the words belong to. */
    attachment: VizierAttachment
    /** The words, when they are known: null while a live voice message is still recognised. */
    transcript: string | null
}

/** A reply the agent spoke: the audio is its own content, not one of the `attachments`. */
export function isAudioReply(
    content: VizierResponseContent | undefined
): content is Extract<VizierResponseContent, { audio_reply: unknown }> {
    return typeof content === 'object' && content !== null && 'audio_reply' in content
}

/**
 * Everything a reply carries to draw. A spoken reply's audio lives in its content, so the
 * attachment list alone is empty and the player would never appear.
 */
export function replyAttachments(
    content: VizierResponseContent | undefined,
    attachments: VizierAttachment[] | undefined
): VizierAttachment[] {
    return isAudioReply(content) ? [content.audio_reply[0], ...(attachments ?? [])] : (attachments ?? [])
}

/**
 * The reply the agent spoke: its recording and the words said in it. A plain message reply has
 * none: the prose it wrote is the reply, not a transcript of some file it attached.
 */
export function replySpoken(content: VizierResponseContent | undefined): Spoken | null {
    if (!isAudioReply(content)) return null
    return { attachment: content.audio_reply[0], transcript: content.audio_reply[1] }
}

export function replyStats(content: VizierResponseContent): VizierResponseStats | undefined {
    if (typeof content !== 'object' || content === null) return undefined
    if ('message' in content) return content.message.stats
    if ('audio_reply' in content) return content.audio_reply[2] ?? undefined
    return undefined
}

export function replyError(content: VizierResponseContent): { kind: string; message: string } | null {
    return typeof content === 'object' && content !== null && 'error' in content ? content.error : null
}

/**
 * "anthropic/claude-sonnet-5-5 · 6.1k in · 712 out · ~$0.03". `totalMs` adds the turn's whole
 * time, for a turn in several parts, whose trails each show only their own.
 */
const CAUSES: Record<string, string> = {
    rate_limited: 'the model was rate limited',
    unavailable: 'the model was unavailable',
    key_rejected: 'the key was rejected',
    no_credit: 'there was no credit left',
    missing: 'the model was missing',
    too_long: 'the chat was too long for it',
    no_images: 'it could not read images',
    no_references: 'it could not use reference images',
    bad_size: 'it did not understand the size',
    paused: 'it was paused after a failure',
    not_connected: 'the provider was not connected',
}

/** The reason in plain words, for hover, focus and screen readers. */
export function reasonWords(reason: RouteReason): string {
    if (reason.kind === 'rule') {
        if (reason.when === 'topic' && reason.topic) return `chosen because the message is about “${reason.topic}”`
        if (reason.when === 'images') return 'chosen because the message has an image'
        if (reason.when === 'long_chat') return 'chosen because the chat is long'
        if (reason.when === 'references') return 'chosen because the request uses reference images'
        return 'chosen by a rule'
    }
    return `the model before it failed (${CAUSES[reason.cause] ?? reason.cause})`
}

/** The quiet "answered by" fact, or null for a direct reply, the usual model, or a collection. */
export function routeFact(stats: VizierResponseStats | undefined, modelName?: string): { model: string; because: string } | null {
    const route = stats?.route
    if (!route?.reason || route.collection) return null
    const answered = route.reason.kind === 'fallback' && stats?.model ? stats.model : route.chosen.model
    return { model: modelName ?? answered, because: reasonWords(route.reason) }
}

/** Price of the other real models that worked on the reply. */
export function alsoUsedCost(stats: VizierResponseStats, prices?: Record<string, Price | null>): number {
    return (stats.also_used ?? []).reduce((total, model) => {
        const price = prices?.[`${model.provider}/${model.model}`]
        if (!price) return total
        return (
            total +
            estimateCost(
                {
                    total_input_tokens: model.input_tokens,
                    total_cached_input_tokens: model.cached_input_tokens ?? 0,
                    total_cache_creation_input_tokens: model.cache_creation_input_tokens ?? 0,
                    total_output_tokens: model.output_tokens,
                },
                price
            )
        )
    }, 0)
}

/** What a reply's footer line and its cost breakdown say. */
export interface ReplyFooter {
    model?: string
    /** The cost, or the token counts when nothing has a price. */
    label: string
    sections: { title: string; rows: { label: string; amount: string; cost?: string }[] }[]
    total?: { label: string; cost: string }
    duration?: string
    estimated: boolean
}

/** A breakdown's rows are often fractions of a cent, finer than a total needs. */
const rowCost = (usd: number) => (usd <= 0 ? '$0' : usd < 0.001 ? '<$0.001' : `$${usd.toFixed(3)}`)

export function replyFooter(
    stats: VizierResponseStats & { provider?: string; model?: string },
    price?: Price | null,
    totalMs?: number,
    prices?: Record<string, Price | null>,
    names?: { provider?: string; model?: string }
): ReplyFooter {
    const provider = names?.provider ?? stats.provider
    const model = names?.model ?? stats.model
    const cached = stats.total_cached_input_tokens ?? 0
    const written = stats.total_cache_creation_input_tokens ?? 0
    const part = (label: string, tokens: number, rate: number | undefined) => ({
        label,
        amount: abbreviate(tokens),
        cost: rate === undefined ? undefined : rowCost((tokens * rate) / 1_000_000),
    })
    const text = [part('Input', Math.max(0, stats.total_input_tokens - cached - written), price?.input)]
    if (cached) text.push(part('Cached input', cached, price ? (price.cache_read ?? price.input) : undefined))
    if (written) text.push(part('Cache write', written, price ? (price.cache_write ?? price.input) : undefined))
    text.push(part('Output', stats.total_output_tokens, price?.output))

    let textCost = price ? estimateCost(stats, price) : undefined
    for (const other of stats.also_used ?? []) {
        const otherPrice = prices?.[`${other.provider}/${other.model}`]
        const usd = otherPrice ? alsoUsedCost({ ...stats, also_used: [other] }, prices) : undefined
        if (usd !== undefined) textCost = (textCost ?? 0) + usd
        text.push({
            label: `${other.provider}/${other.model}`,
            amount: abbreviate(other.input_tokens + other.output_tokens),
            cost: usd === undefined ? undefined : rowCost(usd),
        })
    }

    const images = new Map<string, { count: number; usd?: number }>()
    for (const image of stats.images ?? []) {
        const key = `${image.provider}/${image.model}`
        const before = images.get(key) ?? { count: 0, usd: 0 }
        images.set(key, {
            count: before.count + image.count,
            usd: before.usd === undefined || image.cost_usd == null ? undefined : before.usd + image.cost_usd,
        })
    }
    const priced = [...images.values()].flatMap((i) => (i.usd === undefined ? [] : [i.usd]))
    const unpriced = priced.length < images.size
    const known = textCost !== undefined || priced.length > 0
    const sum = (textCost ?? 0) + priced.reduce((total, usd) => total + usd, 0)
    const partial = known && (unpriced || textCost === undefined)

    const sections: ReplyFooter['sections'] = [{ title: 'Text', rows: text }]
    if (images.size) {
        sections.push({
            title: 'Image generation',
            rows: [...images].map(([label, i]) => ({ label, amount: `×${count(i.count)}`, cost: i.usd === undefined ? 'unpriced' : rowCost(i.usd) })),
        })
    }
    return {
        model: model ? (provider ? `${provider}/${model}` : model) : undefined,
        label: known
            ? `${formatCost(sum)}${partial ? '+' : ''}`
            : `${abbreviate(stats.total_input_tokens)} in · ${abbreviate(stats.total_output_tokens)} out`,
        sections,
        total: known ? { label: partial ? 'Total without unpriced' : 'Total', cost: formatCost(sum) } : undefined,
        duration: totalMs === undefined ? undefined : duration(totalMs),
        estimated: known,
    }
}

export const time = (timestamp?: string) =>
    timestamp ? zoned(timestamp).toLocaleTimeString('en-GB', { hour: '2-digit', minute: '2-digit' }) : ''

export const tokens = count

export function isUserEntry(entry: ChatMessage): boolean {
    return entry.content.Request !== undefined
}
