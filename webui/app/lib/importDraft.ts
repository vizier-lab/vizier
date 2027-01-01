import { create } from 'zustand'
import { ApiError, isAborted } from '../api/client'
import type { AgentDetail, AgentInput } from '../api/endpoints/agents'
import { inspectImport, type ExportPart, type ImportChoices, type ImportPlan, type IntegrationChoice, type SecretChoice } from '../api/endpoints/agentFile'
import { ACTIVITY_LABEL, emptyForm, fromDetail, toInput, type AgentForm } from './agentForm'
import { newDraft, type AgentDraft } from './agentDraft'
import { CONNECTION_GROUPS } from './exportChoice'
import { APP_FEATURE_KINDS } from './integrations'

/**
 * The file being imported. It is held in memory, since a File can't travel in history, and is
 * forgotten once the import page is left.
 */
export type HeldImport =
    | { stage: 'none' }
    /** `sent` is absent where how much has gone can't be known. */
    | { stage: 'sending'; file: File; sent?: number }
    | { stage: 'checking'; file: File }
    | { stage: 'failed'; file: File; reason: string }
    | { stage: 'ready'; file: File; plan: ImportPlan }

type ImportStore = {
    held: HeldImport
    /** A file chosen while another was already read, until the person says to replace it. */
    pending?: File
    /** Changes with every file, so what was entered for one is never shown for the next. */
    seq: number
    /** Sends a file to be checked, in place of the one held. Also how the same file is tried again. */
    open: (file: File) => Promise<void>
    /** Forgets the file, and stops sending it. */
    drop: () => void
}

let sending: AbortController | undefined

export const useImport = create<ImportStore>()((set, get) => ({
    held: { stage: 'none' },
    seq: 0,
    open: async (file) => {
        sending?.abort()
        const mine = (sending = new AbortController())
        const seq = get().seq + 1
        set({ seq, held: { stage: 'sending', file }, pending: undefined })
        // An answer about a file that has been replaced or let go of is nobody's.
        const say = (held: HeldImport) => {
            if (get().seq === seq && !mine.signal.aborted) set({ held })
        }
        try {
            const plan = await inspectImport(file, {
                signal: mine.signal,
                onProgress: ({ sent, total }) => say(total > 0 && sent >= total ? { stage: 'checking', file } : { stage: 'sending', file, sent: total > 0 ? sent / total : undefined }),
            })
            say({ stage: 'ready', file, plan })
        } catch (e) {
            if (!isAborted(e)) say({ stage: 'failed', file, reason: unreadableReason(e) })
        }
    },
    drop: () => {
        sending?.abort()
        sending = undefined
        set((s) => ({ seq: s.seq + 1, held: { stage: 'none' }, pending: undefined }))
    },
}))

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

/** Which of the file's activities use a provider that isn't connected here. A note leaves once its model is changed, or its provider is among `connected`. */
export function modelNotes(plan: ImportPlan, form: AgentForm, connected: string[] = []): string[] {
    const notes = plan.notes.flatMap((note) =>
        note.kind !== 'activity_not_connected' || form.activities[note.activity].provider !== note.provider || connected.includes(note.provider)
            ? []
            : [`${ACTIVITY_LABEL[note.activity]} uses ${note.model}, but ${note.provider} isn’t connected here. Until it is, that work fails.`]
    )
    for (const c of plan.collections ?? []) {
        if (c.state.state === 'will_create') notes.push(`The collection “${c.requirement.name}” will be made when the agent is created.`)
        else if (c.state.state === 'here') notes.push(`The collection “${c.requirement.name}” is already here and will be used as it is.`)
        else if (c.state.state === 'unavailable') notes.push(`The collection “${c.requirement.name}” cannot be used here: ${c.state.reason.replace('_', ' ')}. Choose another model.`)
    }
    return notes
}

/** Every part the file holds, which the page starts with all on. */
export const heldParts = (plan: ImportPlan): ExportPart[] =>
    (Object.keys(plan.parts) as ExportPart[]).filter(
        (p) => (plan.parts[p]?.count ?? 0) > 0
    )

/** What was entered for one connection: keys by their path, or all of its settings. */
export type Entered = { keys?: Record<string, string>; settings?: Record<string, unknown> }

/** What the person decided on the page beyond the agent's settings. */
export type ImportDecisions = {
    parts: ExportPart[]
    /** What comes along, by its name or slug. */
    integrations: string[]
    schedules: string[]
    triggers: string[]
    entered: Record<string, Entered>
    /** Secret values by name. */
    secrets: Record<string, string>
}

/** Everything in the file but what became a feature of the app, and nothing set up yet. */
export function startingDecisions(plan: ImportPlan): ImportDecisions {
    return {
        parts: heldParts(plan),
        integrations: plan.integrations.filter((r) => !APP_FEATURE_KINDS.has(r.kind)).map((r) => r.name),
        schedules: plan.schedules.map((s) => s.slug),
        triggers: plan.triggers.map((t) => t.slug),
        entered: {},
        secrets: {},
    }
}

type Requirement = ImportPlan['integrations'][number]

/** What a connection lacks in the file, by path in its settings. */
export const missingPaths = (r: Requirement): string[] => (r.state === 'needs_key' ? r.missing : [])

const at = (settings: Record<string, unknown> | undefined, path: string): unknown => {
    const dot = path.indexOf('.')
    if (dot < 0) return settings?.[path]
    return (settings?.[path.slice(0, dot)] as Record<string, unknown> | undefined)?.[path.slice(dot + 1)]
}
const filled = (v: unknown) => (typeof v === 'string' ? v.trim() !== '' : Array.isArray(v) ? v.length > 0 : v !== undefined && v !== null)

/** What a connection still lacks with what was entered. A server needs its address or its command, not both. */
export function stillMissing(r: Requirement, entered: Entered | undefined): string[] {
    const remote = r.family === 'mcp' && entered?.settings?.transport === 'http'
    const paths = missingPaths(r).map((path) => (remote && path === 'command' ? 'uri' : path))
    return paths.filter((path) => !filled(entered?.keys?.[path]) && !filled(at(entered?.settings, path)))
}

/** Whether something kept reads this secret: one that only a trigger or a connection left behind uses isn't asked for. */
const wanted = (plan: ImportPlan, r: ImportPlan['secrets'][number], decisions: ImportDecisions) => {
    const left = [
        ...plan.triggers.map((t) => t.slug).filter((slug) => !decisions.triggers.includes(slug)),
        ...plan.integrations.map((i) => i.name).filter((name) => !decisions.integrations.includes(name)),
    ]
    return r.used_by.length === 0 || !r.used_by.every((u) => left.includes(u))
}

/** What needs something from the person, and what of it is still empty. */
export type SetUp = {
    model: boolean
    connections: Requirement[]
    secrets: ImportPlan['secrets']
    /** Kept, and needing nothing. */
    ready: Requirement[]
    /** Keyed as the server names a refusal: `provider`, `requirements.<name>[.<path>]`. */
    problems: Record<string, string>
}

/** `connected`: the chosen model's provider is connected here now, maybe since the file was checked. */
export function setUpOf(plan: ImportPlan, draft: AgentDraft, decisions: ImportDecisions, connected = false): SetUp {
    const kept = plan.integrations.filter((r) => decisions.integrations.includes(r.name))
    const connections = kept.filter((r) => missingPaths(r).length > 0)
    const secrets = plan.secrets.filter((r) => r.state === 'needs_value' && wanted(plan, r, decisions))
    const model = plan.model.state === 'provider_not_connected'
    // In the order the page draws them, so the first is the one Continue goes to.
    const problems: Record<string, string> = {}
    if (model && !connected && draft.form.provider === plan.agent.provider) problems.provider = `${plan.agent.provider} isn’t connected here. Pick another, or connect it in Settings.`
    for (const family of CONNECTION_GROUPS) {
        for (const r of connections.filter((c) => c.family === family)) {
            const [path] = stillMissing(r, decisions.entered[r.name])
            if (path && r.needed) problems[`requirements.${r.name}.${path}`] = `${r.name} needs ${path}.`
        }
    }
    for (const c of plan.collections ?? []) {
        if (c.state.state !== 'unavailable') continue
        const why =
            c.state.reason === 'model_missing'
                ? 'needs another model'
                : c.state.reason === 'role_providers'
                  ? 'your role cannot make it'
                  : 'your role does not allow it'
        problems[`collections.${c.requirement.name}`] = `The collection “${c.requirement.name}” ${why}.`
    }
    for (const r of secrets) if (r.needed && !decisions.secrets[r.name]) problems[`requirements.${r.name}`] = `${r.name} needs a value.`
    return { model, connections, secrets, ready: kept.filter((r) => !connections.includes(r)), problems }
}

/**
 * What Create sends: the page's settings over the file's, so settings the page doesn't show
 * travel unchanged, and every decision. What was entered for something left behind isn't sent.
 */
export function choicesOf(plan: ImportPlan, draft: AgentDraft, decisions: ImportDecisions): ImportChoices {
    const input = toInput(draft.form)
    const on = (items: { slug: string; active: boolean }[], kept: string[]) => Object.fromEntries(items.filter((i) => kept.includes(i.slug)).map((i) => [i.slug, i.active]))
    const secret = (r: ImportPlan['secrets'][number]): [string, SecretChoice][] => {
        if (!wanted(plan, r, decisions)) return [[r.name, { action: 'removed' }]]
        const value = decisions.secrets[r.name]
        return value ? [[r.name, { action: 'set', value }]] : []
    }
    return {
        agent: { ...plan.agent, ...input, tools: { ...plan.agent.tools, ...input.tools } },
        parts: decisions.parts,
        schedules: on(plan.schedules, decisions.schedules),
        triggers: on(plan.triggers, decisions.triggers),
        integrations: Object.fromEntries(
            plan.integrations.map((r): [string, IntegrationChoice] => [r.name, decisions.integrations.includes(r.name) ? { action: 'keep', ...decisions.entered[r.name] } : { action: 'removed' }])
        ),
        secrets: Object.fromEntries(plan.secrets.flatMap(secret)),
    }
}

/** The connection or secret a problem or a refusal is about, if it is about one. */
export function requirementOf(plan: ImportPlan, field: string): string | undefined {
    if (field.startsWith('collections.')) {
        const name = field.slice('collections.'.length)
        return (plan.collections ?? []).map((c) => c.requirement.name).find((n) => name === n || name.startsWith(`${n}.`))
    }
    if (!field.startsWith('requirements.')) return undefined
    const name = field.slice('requirements.'.length)
    // The longest match: a connection may be named like another with a dot after it.
    return [...plan.integrations, ...plan.secrets]
        .map((r) => r.name)
        .filter((n) => name === n || name.startsWith(`${n}.`))
        .sort((x, y) => y.length - x.length)[0]
}

/** Where a refusal is answered: on what to bring, or in the agent's settings, reached from the review. */
export function stepOf(plan: ImportPlan, field: string): 'choose' | 'review' {
    if (requirementOf(plan, field)) return 'choose'
    return field === 'parts' || ['collections.', 'triggers.', 'schedules.'].some((at) => field.startsWith(at)) ? 'choose' : 'review'
}

const LEFT_OUT_WHAT: Record<string, string> = {
    shell: 'Run commands',
    function: 'function',
    secret: 'secret',
    integration: 'connection',
    trigger: 'trigger',
    schedule: 'schedule',
}

const LEFT_OUT_WHY: Record<string, string> = {
    role_shell: 'your role can’t let an agent run commands',
    role_functions: 'your role can’t add functions',
    role_secrets: 'your role can’t set secrets',
    role_integrations: 'your role can’t add connections',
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
