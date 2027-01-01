import { transport } from '../transport'
import { api, request } from '../client'
import type { UploadInit } from '../transport/common'
import type { AgentInput, AgentSaved } from './agents'
import type { IntegrationFamily } from './integrations'

export type ExportPart = 'memories' | 'journal' | 'artifacts' | 'history'

export interface PartSize {
    count: number
    bytes: number
}

/** One connection, schedule or trigger an export can hold. Never its settings. */
export interface ExportItem {
    /** A connection's id, or a slug. */
    id: string
    name: string
    enabled: boolean
    /** A connection's or a trigger's kind. */
    kind?: string | null
    /** Connections only. */
    family?: IntegrationFamily | null
    /** Schedules only. */
    schedule?: { cron: string } | { at: string } | null
}

/** What an export of the agent would hold, and whether the caller may include chat history. */
export interface ExportSummary {
    parts: Partial<Record<ExportPart, PartSize>>
    secrets: number
    history_allowed: boolean
    history_reason?: string
    other_authors: number
    /** About what the agent's own definition takes, whatever goes with it. */
    definition_bytes: number
    integration_items: ExportItem[]
    schedule_items: ExportItem[]
    trigger_items: ExportItem[]
    /** Collections that travel with the agent. */
    collections?: string[]
}

/** What to put in the file. An item is in it only when it is listed. */
export interface ExportSelection {
    parts: ExportPart[]
    settings: boolean
    integrations: string[]
    schedules: string[]
    triggers: string[]
}

const base = (agentId: string) => `/agents/${encodeURIComponent(agentId)}/export`

export const exportSummary = (agentId: string) => api.get<ExportSummary>(`${base(agentId)}/summary`)

/** A browser download, or on the desktop the system's save dialog. */
export const saveExport = (agentId: string, filename: string, selection: ExportSelection, signal?: AbortSignal) =>
    transport.saveFile(base(agentId), filename, selection, signal)

export type RequirementState =
    | { state: 'met' }
    | { state: 'needs_key'; missing: string[] }
    | { state: 'needs_value' }
    | { state: 'provider_not_connected' }

export interface IntegrationRequirement {
    name: string
    kind: string
    family: string
    purpose?: string
    needed: boolean
    enabled: boolean
    settings: Record<string, unknown>
    needs: string[]
    used_by: string[]
}

export interface SecretRequirement {
    name: string
    purpose?: string
    needed: boolean
    used_by: string[]
}

export interface ScheduleDefinition {
    slug: string
    title: string
    instruction: string
    schedule: { cron: string } | { at: string }
    active: boolean
}

export interface TriggerDefinition {
    slug: string
    kind: string
    title: string
    instruction: string
    active: boolean
}

export interface LeftOut {
    what: 'shell' | 'function' | 'secret' | 'integration' | 'trigger' | 'schedule'
    name: string
    reason: string
}

/** What importing a file would do: the answer to inspecting it. */
export type PlanNote =
    | { kind: 'newer_vizier'; version: string; unknown_keys: string[] }
    /** An activity has a model of its own from a provider that isn't connected here. */
    | { kind: 'activity_not_connected'; activity: 'learning' | 'scheduled' | 'triggers' | 'review'; provider: string; model: string }

export type PlannedCollectionState =
    | { state: 'here'; id: string }
    | { state: 'will_create' }
    | { state: 'unavailable'; reason: 'model_missing' | 'role_providers' | 'role_models' }

export interface PlannedCollection {
    requirement: { ref: string; name: string; models: { id: string; name: string; kind: string }[] }
    state: PlannedCollectionState
    unavailable: { provider: string; model: string }[]
}

export interface ImportPlan {
    file: { form: 'archive' | 'vizierfile' | 'folder'; bytes: number; vizier_version: string; written_at?: string }
    agent: AgentInput
    parts: Partial<Record<ExportPart, PartSize>>
    model: RequirementState
    collections?: PlannedCollection[]
    integrations: (IntegrationRequirement & RequirementState)[]
    secrets: (SecretRequirement & RequirementState)[]
    schedules: ScheduleDefinition[]
    triggers: TriggerDefinition[]
    left_out: LeftOut[]
    notes: PlanNote[]
}

export type IntegrationChoice = { action: 'keep'; keys?: Record<string, string>; settings?: Record<string, unknown> } | { action: 'removed' }
export type SecretChoice = { action: 'set'; value: string } | { action: 'removed' }

/** Everything the import page sends with Create. */
export interface ImportChoices {
    agent: AgentInput
    parts: ExportPart[]
    schedules: Record<string, boolean>
    triggers: Record<string, boolean>
    integrations: Record<string, IntegrationChoice>
    secrets: Record<string, SecretChoice>
}

/** A picked item that is no longer there, from a refused export. */
export type GoneItem = { what: 'integration' | 'schedule' | 'trigger'; id: string }

/** Reads the file without writing anything. */
export function inspectImport(file: File, init?: UploadInit): Promise<ImportPlan> {
    const form = new FormData()
    form.append('file', file)
    return request<ImportPlan>('POST', '/agents/import/inspect', form, init)
}

/** Creates the agent from the file, all or nothing. Answers as creating an agent does. */
export function importAgent(file: File, choices: ImportChoices, init?: UploadInit): Promise<AgentSaved> {
    const form = new FormData()
    form.append('file', file)
    form.append('choices', JSON.stringify(choices))
    return request<AgentSaved>('POST', '/agents/import', form, init)
}
