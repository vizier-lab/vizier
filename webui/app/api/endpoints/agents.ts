import type { Effort } from '../../lib/effort'
import type { AgentProfile, AgentState } from '@vizier/design'
import { api } from '../client'
import type { AgentAccess } from '../../lib/access'

export type StoppedWork = { work: string; provider: string; model: string; name: string; reason: 'not_allowed' | 'missing' }

export type Agent = {
    agent_id: string
    name: string
    description?: string
    avatar_url?: string
    /** The face an owner chose; absent for an agent that never had one, which draws its plain sigil. */
    profile?: AgentProfile | null
    owner_username?: string
    owner_id?: string
    shared_to?: string[]
    /** What the current person may do on this agent; absent on a server older than spec 074. */
    access?: AgentAccess | null
    stopped_work?: StoppedWork[]
}

export type AgentRunState = 'starting' | 'running' | 'failed' | 'stopped'

export type AgentHealth = {
    agent_id: string
    alive: boolean
    /** A turn is running now. */
    live?: boolean
    state: AgentRunState
    last_error?: string
    failures: number
    next_retry_at?: string
    warnings?: string[]
    model?: { provider: string; model: string; context_window?: number | null; max_output?: number | null; effort?: Effort | null }
}

export type SetupDownload = {
    kind?: string
    label?: string
    /** Bytes done; `total` 0 means the size is unknown. */
    completed?: number
    total?: number
    status?: string
    error?: string
    /** Legacy/derived 0..1, when a source reports it. */
    progress?: number
    name?: string
    [k: string]: unknown
}

export type SetupState = {
    agent_id: string
    /** The agent's display name; a create build may not be in the agent store yet. */
    name?: string
    phase: string
    message: string
    error?: string
    downloads: SetupDownload[]
}

export const listAgents = () => api.get<Agent[]>('/agents')
export const agentsHealth = () => api.get<AgentHealth[]>('/agents/health')
export const setupStates = () =>
    api
        .get<{ setups: SetupState[] }>('/utils/setup-state')
        .then((r) => (r?.setups ?? []).map((s) => ({ ...s, downloads: s.downloads ?? [] })))

export type ShellConfig =
    | { environment: 'local'; path: string; env?: Record<string, string> | null }
    | {
          environment: 'docker'
          image: { source: 'pull'; name: string } | { source: 'dockerfile'; path: string; name: string }
          container_name: string
          env?: Record<string, string> | null
      }

export type ReadImageSettings = { provider?: string | null; model?: string | null }

/** Where a half of an agent's speech runs: nowhere, on the server, or on the person's computer. */
export type SpeechPlace = 'off' | 'server' | 'device'
/** The settings are there only for `device`, for the app to listen and speak as the agent does. */
export type AgentSpeech = {
    hears: { runs: SpeechPlace; model?: string; language?: string | null }
    speaks: { runs: SpeechPlace; model?: string; voice?: string; speed?: number }
}

/** `GET /agents/{id}`. */
/** One activity's own model and thinking effort; what is left out follows the chat's. */
export type ActivitySetting = { provider?: string | null; model?: string | null; effort?: Effort | null }
export type Activities = { learning?: ActivitySetting | null; scheduled?: ActivitySetting | null; triggers?: ActivitySetting | null; review?: ActivitySetting | null }

export type AgentDetail = {
    agent_id: string
    access?: AgentAccess | null
    name: string
    description?: string | null
    provider: string
    model: string
    system_prompt?: string | null
    thinking_depth: number
    checkpoint_threshold: number
    max_tokens?: number | null
    context_window?: number | null
    shell?: ShellConfig | null
    fetch: boolean
    http_client: boolean
    prompt_timeout: string
    /** Whether it learns from each chat once the chat is quiet. */
    reflection_enabled: boolean
    dream_enabled: boolean
    dream_schedule?: string | null
    /** How hard the model thinks in chats. */
    effort?: Effort | null
    activities?: Activities
    tools_timeout: string
    avatar_url?: string | null
    profile?: AgentProfile | null
    silent_read_initiative_chance: number
    tts: boolean
    tts_settings?: Record<string, unknown> | null
    stt: boolean
    stt_settings?: Record<string, unknown> | null
    /** The agent can hold a live voice call: it has a recogniser. Without a voice it answers in text. */
    live_voice?: boolean
    /** What a call still needs, or `null`. Absent on a server older than the field. */
    live_voice_missing?: 'recognizer' | null
    /** How long a silence ends the utterance (G1). Absent on a server older than the field. */
    live_voice_end_of_utterance_ms?: number
    /** Where its speech runs. Absent on a server older than the field, where it is the server's. */
    speech?: AgentSpeech
    read_image: boolean
    read_image_settings?: ReadImageSettings | null
    image_gen: boolean
    image_gen_settings?: Record<string, unknown> | null
    embedding?: { provider: string; model: string } | null
    indexer?: { kind: string } | null
    stopped_work?: StoppedWork[]
}

/** `POST`/`PUT /agents`. */
export type AgentInput = {
    agent_id: string
    name: string
    description?: string | null
    provider: string
    model: string
    system_prompt?: string | null
    thinking_depth?: number
    checkpoint_threshold?: number
    max_tokens?: number | null
    context_window?: number | null
    prompt_timeout?: string
    reflection_enabled?: boolean
    dream_enabled?: boolean
    dream_schedule?: string | null
    /** How hard the model thinks in chats. */
    effort?: Effort | null
    activities?: Activities
    avatar_url?: string | null
    /** Only on create: a saved agent's face changes through `updateProfile`. */
    profile?: AgentProfile | null
    silent_read_initiative_chance?: number
    embedding?: { provider: string; model: string } | null
    indexer?: { kind: string } | null
    tools?: {
        shell?: ShellConfig | null
        fetch?: boolean
        http_client?: boolean
        timeout?: string
        tts?: boolean
        tts_settings?: Record<string, unknown> | null
        stt?: boolean
        stt_settings?: Record<string, unknown> | null
        read_image?: boolean
        read_image_settings?: ReadImageSettings | null
        image_gen?: boolean
        image_gen_settings?: Record<string, unknown> | null
        /**
         * The live conversation's own switch. Absent means "leave it as it is" —
         * the server keeps what is stored — so a page that never showed the switch cannot end a
         * session by saving.
         */
        live_voice?: LiveVoiceInput
    }
}

/** `tools.live_voice` on the way in. */
export type LiveVoiceInput = {
    enabled: boolean
    settings?: {
        idle_stop_seconds?: number
        max_utterance_seconds?: number
        end_of_utterance_ms?: number
    } | null
}

/** A saved agent, with anything about its model worth knowing. */
export type AgentSaved = Agent & { warnings: { code?: string; message?: string }[] }

export const getAgent = (id: string) => api.get<AgentDetail>(`/agents/${encodeURIComponent(id)}`)
export const createAgent = (input: AgentInput) => api.post<AgentSaved>('/agents', input)
export const updateAgent = (input: AgentInput) => api.put<AgentSaved>(`/agents/${encodeURIComponent(input.agent_id)}`, input)
/**
 * What `PUT /agents/{id}/profile` takes: the whole face, so a field left out goes back to its
 * default (the plain sigil, the pattern from the agent id, no picture).
 */
export type ProfileBody = AgentProfile & { avatar_url?: string | null }
export type ProfileSaved = { profile?: AgentProfile | null; avatar_url?: string | null }

/** Saves the owner's face. Unlike a config save it never rebuilds the agent. */
export const updateProfile = (id: string, body: ProfileBody) => api.put<ProfileSaved>(`/agents/${encodeURIComponent(id)}/profile`, body)
export const deleteAgent = (id: string) => api.delete<string>(`/agents/${encodeURIComponent(id)}`)
/** A share level; a share whose grants match none reads `custom`. */
export type SharePreset = 'chat' | 'collaborator' | 'full'

export type ShareView = {
    user_id: string
    username?: string | null
    preset: SharePreset | 'custom'
    grants: string[]
    /** Grants the sharee's role makes ineffective (`model_override`, `share_conversations`). */
    unavailable: string[]
}

export type Sharing = { shared_to: string[]; shares: ShareView[] }

export const getSharing = (id: string) => api.get<Sharing>(`/agents/${encodeURIComponent(id)}/sharing`)
/** Applied in order: `add` (Chat), `set` (a preset), `remove`. */
export const updateSharing = (
    id: string,
    change: { add?: string[]; set?: { user_id: string; preset: SharePreset }[]; remove?: string[] },
) => api.patch<Sharing>(`/agents/${encodeURIComponent(id)}/sharing`, change)

/** The dot an agent shows: up is live, a turn in progress is running; failures and start-up states beat both. */
export function agentState(h?: AgentHealth): AgentState {
    if (!h) return 'live' 
    if (h.state === 'failed') return h.next_retry_at ? 'retrying' : 'failed'
    if (h.state === 'starting') return 'starting'
    if (h.state === 'stopped') return 'stopped'
    return h.live ? 'running' : 'live'
}
