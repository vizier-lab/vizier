import { ApiError } from '../api/client'
import type { AgentDetail, AgentInput } from '../api/endpoints/agents'
import type { ExportPart, ImportChoices, ImportPlan, IntegrationChoice, SecretChoice } from '../api/endpoints/agentFile'
import { ACTIVITY_LABEL, emptyForm, fromDetail, toInput, type AgentForm } from './agentForm'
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
        effort: a.effort,
        activities: a.activities,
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

/** What to know about the file's models before creating: which ones have no provider here. A row leaves once its model was changed. */
export function modelNotes(plan: ImportPlan, form: AgentForm): string[] {
    const notes: string[] = []
    if (plan.model.state === 'provider_not_connected' && form.provider === plan.agent.provider)
        notes.push(`From the file. ${plan.agent.provider} isn’t connected here.`)
    for (const note of plan.notes) {
        if (note.kind !== 'activity_not_connected' || form.activities[note.activity].provider !== note.provider) continue
        notes.push(`${ACTIVITY_LABEL[note.activity]} uses ${note.model}, but ${note.provider} isn’t connected here. Until it is, that work fails.`)
    }
    return notes
}

/** Every part the file holds, which the page starts with all on. */
export const heldParts = (plan: ImportPlan): ExportPart[] =>
    (Object.keys(plan.parts) as ExportPart[]).filter(
        (p) => (plan.parts[p]?.count ?? 0) > 0
    )

/** What the person decided on the page beyond the settings: keys, secret values, and what is on. */
export type ImportDecisions = {
    integrations: Record<string, IntegrationChoice>
    secrets: Record<string, SecretChoice>
    schedules: Record<string, boolean>
    triggers: Record<string, boolean>
}

/** Every schedule and trigger as it was exported, and nothing set up yet. */
export function startingDecisions(plan: ImportPlan): ImportDecisions {
    return {
        integrations: {},
        secrets: {},
        schedules: Object.fromEntries(plan.schedules.map((s) => [s.slug, s.active])),
        triggers: Object.fromEntries(plan.triggers.map((t) => [t.slug, t.active])),
    }
}

/**
 * What Create sends: the page's settings over the file's, so settings the page doesn't show
 * travel unchanged, the parts kept, and every decision.
 */
export function choicesOf(plan: ImportPlan, draft: AgentDraft, parts: ExportPart[], decisions: ImportDecisions = startingDecisions(plan)): ImportChoices {
    const input = toInput(draft.form)
    return {
        agent: { ...plan.agent, ...input, tools: { ...plan.agent.tools, ...input.tools } },
        parts,
        ...decisions,
    }
}

/** The keys an integration still needs here, by path in its settings. */
export const missingKeys = (r: ImportPlan['integrations'][number]): string[] => (r.state === 'needs_key' ? r.missing : [])

/** Whether a requirement still needs something before Create, given what the person entered. */
export function integrationReady(r: ImportPlan['integrations'][number], choice: IntegrationChoice | undefined): boolean {
    if (choice?.action === 'removed') return true
    const keys = choice?.action === 'keep' ? (choice.keys ?? {}) : {}
    return missingKeys(r).every((path) => !!keys[path])
}

export const secretReady = (r: ImportPlan['secrets'][number], choice: SecretChoice | undefined): boolean =>
    r.state !== 'needs_value' || choice?.action === 'removed' || (choice?.action === 'set' && choice.value !== '')

/**
 * What stops Create, keyed as the server names it (`requirements.<name>[.<path>]`, `provider`), so a
 * refusal from either lands on the same row.
 */
export function requirementProblems(plan: ImportPlan, draft: AgentDraft, decisions: ImportDecisions): Record<string, string> {
    const problems: Record<string, string> = {}
    if (plan.model.state === 'provider_not_connected' && draft.form.provider === plan.agent.provider)
        problems.provider = `${plan.agent.provider} isn’t connected here. Pick another, or connect it in Settings.`
    for (const r of plan.integrations) {
        if (!r.needed || integrationReady(r, decisions.integrations[r.name])) continue
        const keys = decisions.integrations[r.name]?.action === 'keep' ? ((decisions.integrations[r.name] as { keys?: Record<string, string> }).keys ?? {}) : {}
        const path = missingKeys(r).find((p) => !keys[p])
        problems[`requirements.${r.name}.${path}`] = `${r.name} needs ${path}.`
    }
    for (const r of plan.secrets) {
        if (r.needed && !secretReady(r, decisions.secrets[r.name])) problems[`requirements.${r.name}`] = `${r.name} needs a value.`
    }
    return problems
}

/** The section of the import page a problem's row is in. */
export function importSectionOf(plan: ImportPlan, field: string): string | undefined {
    if (!field.startsWith('requirements.')) return undefined
    const name = field.slice('requirements.'.length)
    const integration = plan.integrations.find((r) => name === r.name || name.startsWith(`${r.name}.`))
    if (integration) return `import-${integration.family}`
    return plan.secrets.some((r) => r.name === name) ? 'import-secrets' : undefined
}

/** Whether a problem's field is about this requirement. */
export const isAbout = (field: string, name: string) => field === `requirements.${name}` || field.startsWith(`requirements.${name}.`)

const LEFT_OUT_WHAT: Record<string, string> = {
    shell: 'Run commands',
    function: 'function',
    secret: 'secret',
    integration: 'integration',
    trigger: 'trigger',
    schedule: 'schedule',
}

const LEFT_OUT_WHY: Record<string, string> = {
    role_shell: 'your role can’t let an agent run commands',
    role_functions: 'your role can’t add functions',
    role_secrets: 'your role can’t set secrets',
    role_integrations: 'your role can’t add integrations',
    role_public_webhooks: 'your role can’t open public webhooks',
    kind_unavailable: 'this install doesn’t have it',
    kind_turned_off: 'turned off on this install',
}

/** What the import leaves out, in the person's words, for the note at the top of the page. */
export function leftOutItems(plan: ImportPlan): { name: string; reason: string }[] {
    return plan.left_out.map((l) => ({
        name: l.what === 'shell' ? LEFT_OUT_WHAT.shell : `${l.name} (${LEFT_OUT_WHAT[l.what] ?? l.what})`,
        reason: LEFT_OUT_WHY[l.reason] ?? l.reason,
    }))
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
