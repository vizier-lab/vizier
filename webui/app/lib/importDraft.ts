import { ApiError } from '../api/client'
import type { AgentDetail, AgentInput } from '../api/endpoints/agents'
import type {
    ExportPart,
    ImportChoices,
    ImportPlan,
} from '../api/endpoints/agentFile'
import { emptyForm, fromDetail, toInput } from './agentForm'
import { newDraft, type AgentDraft } from './agentDraft'

/** The file picked from the rail's + and what inspecting it answered. */
export type ImportDraft = { file: File; plan: ImportPlan }

// Held in memory for one visit to the import page, like a draft in the router state: the file is
// a File, which can't travel in history, and it must be forgotten once the page is left.
let held: ImportDraft | undefined

export function holdImport(draft: ImportDraft) {
    held = draft
}

/** The held import, if the page was opened from the rail's +. */
export const heldImport = (): ImportDraft | undefined => held

/** Forgets the file, when the import page is left. */
export function dropImport() {
    held = undefined
}

const DEFAULTS = emptyForm()

/** The file's agent as the settings page shows it. */
export function detailOf(a: AgentInput): AgentDetail {
    const t = a.tools ?? {}
    return {
        agent_id: a.agent_id,
        name: a.name,
        description: a.description,
        provider: a.provider,
        model: a.model,
        system_prompt: a.system_prompt,
        thinking_depth: a.thinking_depth ?? Number(DEFAULTS.thinkingDepth),
        checkpoint_threshold:
            a.checkpoint_threshold ?? Number(DEFAULTS.checkpointPercent) / 100,
        max_tokens: a.max_tokens,
        context_window: a.context_window,
        shell: t.shell,
        fetch: t.fetch ?? true,
        http_client: t.http_client ?? true,
        prompt_timeout: a.prompt_timeout ?? DEFAULTS.promptTimeout,
        reflection_enabled: a.reflection_enabled ?? true,
        dream_enabled: a.dream_enabled ?? false,
        dream_schedule: a.dream_schedule,
        dream_provider: a.dream_provider,
        dream_model: a.dream_model,
        tools_timeout: t.timeout ?? DEFAULTS.toolsTimeout,
        avatar_url: a.avatar_url,
        profile: a.profile,
        silent_read_initiative_chance: a.silent_read_initiative_chance ?? 0,
        tts: t.tts ?? false,
        tts_settings: t.tts_settings,
        stt: t.stt ?? false,
        stt_settings: t.stt_settings,
        read_image: t.read_image ?? false,
        read_image_settings: t.read_image_settings,
        image_gen: t.image_gen ?? false,
        image_gen_settings: t.image_gen_settings,
        embedding: a.embedding,
        indexer: a.indexer,
    }
}

/** The Custom page's draft, filled in from the file. The file's integrations come as requirements, not as Custom's starting addons. */
export function draftOf(plan: ImportPlan): AgentDraft {
    return {
        ...newDraft('custom', fromDetail(detailOf(plan.agent))),
        idEdited: true,
        addons: [],
    }
}

/** Every part the file holds, which the page starts with all on. */
export const heldParts = (plan: ImportPlan): ExportPart[] =>
    (Object.keys(plan.parts) as ExportPart[]).filter(
        (p) => (plan.parts[p]?.count ?? 0) > 0
    )

/**
 * What Create sends: the page's settings over the file's, so settings the page doesn't show
 * travel unchanged, the parts kept, and each schedule and trigger with its on or off.
 */
export function choicesOf(
    plan: ImportPlan,
    draft: AgentDraft,
    parts: ExportPart[]
): ImportChoices {
    const input = toInput(draft.form)
    return {
        agent: {
            ...plan.agent,
            ...input,
            tools: { ...plan.agent.tools, ...input.tools },
        },
        parts,
        schedules: Object.fromEntries(
            plan.schedules.map((s) => [s.slug, s.active])
        ),
        triggers: Object.fromEntries(
            plan.triggers.map((t) => [t.slug, t.active])
        ),
        integrations: {},
        secrets: {},
    }
}

const UNREADABLE: Record<string, string> = {
    not_vizier: 'It isn’t a file exported from Vizier.',
    damaged: 'It is damaged, or was changed after it was exported.',
    newer_format:
        'It was written in a format this version of Vizier doesn’t know. Update Vizier to import it.',
    unsafe_path: 'It holds a path outside the agent, so it wasn’t opened.',
}

/** Why a picked file wasn't opened, in the person's words. Nothing was changed either way. */
export function unreadableReason(e: unknown): string {
    if (e instanceof ApiError && e.code === 'file_unreadable') {
        const reason = (e.data as { reason?: string } | undefined)?.reason
        if (reason && UNREADABLE[reason]) return UNREADABLE[reason]
    }
    return e instanceof Error ? e.message : 'It couldn’t be read.'
}
