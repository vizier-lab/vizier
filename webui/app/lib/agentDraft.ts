import type { IntegrationFamily, Kind } from '../api/endpoints/integrations'
import { emptyForm, newAgentForm, problems, type AgentForm } from './agentForm'

/** An addon chosen before the agent exists, with the settings it was given. */
export type DraftAddon = { kind: string; name: string; settings: Record<string, unknown> }

/** Which kinds of connection the agent may change on its own: self-management. */
export type SelfManage = Record<IntegrationFamily, boolean>

/**
 * Everything Guided and Custom fill in before the agent exists. Nothing of it is saved until
 * Create, and Guided hands the whole of it to Custom.
 */
export type AgentDraft = {
    form: AgentForm
    /** True once the ID was typed, so it stops following the name. */
    idEdited: boolean
    addons: DraftAddon[]
    selfManage: SelfManage
    origin: 'guided' | 'custom'
}

export const NO_SELF_MANAGE: SelfManage = { addon: false, channel: false, mcp: false }

/** The addons Custom starts with: reading the web and working with documents. */
export const STARTING_ADDONS = ['http', 'office'] as const

/** The starting addons, as a draft holds them before any settings are given. */
export const startingAddonList = (kinds: Pick<Kind, 'id' | 'name'>[] = []): DraftAddon[] =>
    STARTING_ADDONS.map((id) => ({ kind: id, name: kinds.find((k) => k.id === id)?.name ?? (id === 'http' ? 'HTTP' : 'Office'), settings: {} }))

/** The draft without addons that are off for the whole install: the agent could not be given them. */
export function withoutTurnedOff(draft: AgentDraft, kinds: TurnedOff[]): AgentDraft {
    const addons = draft.addons.filter((a) => !isOff(a.kind, kinds))
    return addons.length === draft.addons.length ? draft : { ...draft, addons }
}

type TurnedOff = Pick<Kind, 'id' | 'turned_off'>
const isOff = (id: string, kinds: TurnedOff[]) => !!kinds.find((k) => k.id === id)?.turned_off

/** True while the addons are still the ones a new draft starts with. */
function startingAddons(addons: DraftAddon[], kinds: TurnedOff[]) {
    const starting = STARTING_ADDONS.filter((id) => !isOff(id, kinds))
    const added = addons.filter((a) => !isOff(a.kind, kinds))
    return added.length === starting.length && starting.every((id) => added.some((a) => a.kind === id))
}

export function newDraft(origin: AgentDraft['origin'], form: AgentForm = newAgentForm()): AgentDraft {
    return { form, idEdited: false, addons: startingAddonList(), selfManage: { ...NO_SELF_MANAGE }, origin }
}

/** Whether the row is on: any one of the three kinds allowed. */
export const selfManageOn = (sm: SelfManage) => sm.addon || sm.channel || sm.mcp

/** Turning the row on allows all three; unticking the last one turns the row off. */
export function toggleSelfManage(on: boolean): SelfManage {
    return on ? { addon: true, channel: true, mcp: true } : { ...NO_SELF_MANAGE }
}

export function setSelfManage(sm: SelfManage, family: IntegrationFamily, on: boolean): SelfManage {
    return { ...sm, [family]: on }
}

/** The families to grant once the agent exists. */
export const grantedFamilies = (sm: SelfManage) => (Object.keys(sm) as IntegrationFamily[]).filter((f) => sm[f])

/** A required field an addon declares that has no value yet, by its label. */
export function missingAddonFields(kind: Pick<Kind, 'fields'>, settings: Record<string, unknown>): string[] {
    return kind.fields
        .filter((f) => f.required)
        .filter((f) => {
            const v = settings[f.key] ?? f.default
            return v === undefined || v === null || (typeof v === 'string' && v.trim() === '')
        })
        .map((f) => f.label)
}

export type DraftPage = 'who' | 'model' | 'abilities' | 'all'

/** What is missing before a page (or the whole draft) can go on, by field. */
export function draftProblems(draft: AgentDraft, page: DraftPage, kinds: Pick<Kind, 'id' | 'name' | 'fields'>[] = []): Record<string, string> {
    const f = draft.form
    const out: Record<string, string> = {}
    if (page === 'who' || page === 'all') {
        Object.assign(out, problems(f, 'config'))
        // Guided asks what the agent is for: it becomes the prompt, which Custom may leave empty.
        if (draft.origin === 'guided' && !f.systemPrompt.trim()) out.systemPrompt = 'Say what it should help with.'
    }
    if (page === 'model' || page === 'all') Object.assign(out, problems(f, 'models'))
    if (page === 'abilities' || page === 'all') {
        if (f.imageGen && !f.imageGenProvider) out.imageGen = 'Choose who draws, or untick Draw pictures.'
        for (const addon of draft.addons) {
            const kind = kinds.find((k) => k.id === addon.kind)
            const missing = kind ? missingAddonFields(kind, addon.settings) : []
            if (missing.length) out[`addon:${addon.kind}`] = `${addon.name} needs ${missing.join(', ')}.`
        }
    }
    return out
}

/** Whether anything was entered, so closing should ask before throwing it away. */
export function hasAnswers(draft: AgentDraft, kinds: TurnedOff[] = []): boolean {
    const blank = emptyForm()
    const f = draft.form
    return (
        !!f.name.trim() ||
        !!f.description.trim() ||
        !!f.systemPrompt.trim() ||
        !!f.model ||
        !!f.avatarUrl ||
        f.tts !== blank.tts ||
        f.stt !== blank.stt ||
        f.imageGen !== blank.imageGen ||
        f.reflectionEnabled !== blank.reflectionEnabled ||
        f.dreamEnabled !== blank.dreamEnabled ||
        !startingAddons(draft.addons, kinds) ||
        selfManageOn(draft.selfManage)
    )
}
