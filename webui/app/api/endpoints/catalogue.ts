import type { Effort } from '../../lib/effort'
import { api } from '../client'

export type ProviderGuide = {
    intro: string
    steps: { title: string; body: string }[]
    policy: { language: string; code: string }
    links: { label: string; url: string }[]
}

export type ProviderSummary = {
    id: string
    name: string
    origin: 'catalogue' | 'builtin' | 'custom' | 'collection'
    kind: string
    dialect?: string | null
    logo?: string | null
    /** The logo has its own colours; the others are drawn in the text colour. */
    logo_full_color?: boolean
    model_count: number
    connection: { status: 'connected' | 'missing' | 'unreachable'; source?: string | null }
    popular: boolean
    fields: ('api_key' | 'endpoint' | 'base_url' | 'access_token' | 'account_id' | 'access_key_id' | 'secret_access_key' | 'session_token' | 'region')[]
    endpoint?: string | null
    doc?: string | null
    /** The in-form setup guide, when this provider has one. */
    guide?: ProviderGuide | null
}

export type ModelSummary = {
    id: string
    name: string
    default: boolean
    logo?: string | null
    logo_full_color?: boolean
    release_date?: string | null
    knowledge?: string | null
    limit: { context?: number | null; input?: number | null; output?: number | null }
    caps: { tool_call?: boolean | null; reasoning?: boolean | null; image_input?: boolean | null; attachment?: boolean | null; effort?: Effort[] }
    cost?: { input: number; output: number; cache_read?: number | null; cache_write?: number | null } | null
    status: 'active' | 'beta' | 'alpha' | 'deprecated'
    origin?: string
    /// True when a collection model has rules that choose the real model per message.
    routed?: boolean
    /// The usual real model's name behind a collection model, when known.
    runs_on?: string | null
}

/** Providers an agent can run on: everything but the media-only ones (speech, embeddings). */
export const chatProviders = () =>
    api.get<ProviderSummary[]>('/catalogue/providers').then((all) => (all ?? []).filter((p) => p.kind !== 'media'))
export const providerModels = (id: string, capability?: 'chat' | 'image', forAgent?: string) => {
    const q = new URLSearchParams()
    if (capability) q.set('capability', capability)
    if (forAgent) q.set('for_agent', forAgent)
    const suffix = q.size ? `?${q}` : ''
    return api.get<ModelSummary[]>(`/catalogue/providers/${encodeURIComponent(id)}/models${suffix}`)
}

/** Every provider the catalogue lists, for the "Add a provider" grid. */
export const allProviders = (forAgent?: string) =>
    api.get<ProviderSummary[]>(`/catalogue/providers${forAgent ? `?for_agent=${encodeURIComponent(forAgent)}` : ''}`)

/** The providers that can draw pictures, and the collections with image models. */
export const imageProviders = () => api.get<ProviderSummary[]>('/catalogue/providers?kind=image')

/** One of OpenRouter's media model capabilities. */
export type MediaCapability = 'speech' | 'transcription' | 'image'

/** One entry in a capability's list: the model plus whether it is the documented default. */
export type MediaModelSummary = {
    id: string
    name: string
    default: boolean
    /** False only for a documented default injected because the fetched list no longer has it. */
    listed: boolean
    voices: string[]
    aspect_ratios: string[]
    resolutions: string[]
}

/** One capability's listing and refresh status. */
export type MediaModels = {
    capability: MediaCapability
    source: 'bundled' | 'cached'
    fetched_at: string
    checked_at?: string | null
    default_voice?: string | null
    refresh: {
        enabled: boolean
        ttl: string
        in_progress: boolean
        last_error?: string | null
        failed_at?: string | null
    }
    models: MediaModelSummary[]
}

export const mediaModels = (capability: MediaCapability) =>
    api.get<MediaModels>(`/catalogue/media-models?capability=${capability}`)

/** A person-triggered refresh; needs `settings:providers`. */
export const refreshMediaModels = (capability: MediaCapability) =>
    api.post<MediaModels>(`/catalogue/media-models/${capability}/refresh`)
