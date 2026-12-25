import { transport } from '../transport'
import { api, request } from '../client'
import type { AgentInput, AgentSaved } from './agents'

export type ExportPart = 'memories' | 'journal' | 'artifacts' | 'history'

export interface PartSize {
    count: number
    bytes: number
}

/** What an export of the agent would hold, and whether the caller may include chat history. */
export interface ExportSummary {
    parts: Partial<Record<ExportPart, PartSize>>
    schedules: number
    triggers: number
    integrations: number
    secrets: number
    history_allowed: boolean
    history_reason?: string
    other_authors: number
}

export interface ExportChoice {
    parts: ExportPart[]
    schedules: boolean
    triggers: boolean
}

const base = (agentId: string) => `/agents/${encodeURIComponent(agentId)}/export`

export const exportSummary = (agentId: string) => api.get<ExportSummary>(`${base(agentId)}/summary`)

/** The file's name, as the server names it: `<id>.vz`, or `<Name>.Vizierfile` without parts. */
export function exportFileName(agentId: string, agentName: string, choice: ExportChoice): string {
    if (choice.parts.length > 0) return `${agentId}.vz`
    const name = agentName.replace(/[^\p{L}\p{N}_-]/gu, '-').replace(/^-+|-+$/g, '')
    return `${name || agentId}.Vizierfile`
}

export function exportPath(agentId: string, choice: ExportChoice): string {
    const query = new URLSearchParams({ parts: choice.parts.join(',') })
    if (choice.schedules) query.set('schedules', '1')
    if (choice.triggers) query.set('triggers', '1')
    return `${base(agentId)}?${query}`
}

/** A browser download, or on the desktop the system's save dialog. */
export const saveExport = (agentId: string, agentName: string, choice: ExportChoice) =>
    transport.saveFile(exportPath(agentId, choice), exportFileName(agentId, agentName, choice))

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
    | { kind: 'activity_not_connected'; activity: 'learning' | 'scheduled' | 'triggers'; provider: string; model: string }

export interface ImportPlan {
    file: { form: 'archive' | 'vizierfile' | 'folder'; bytes: number; vizier_version: string; written_at?: string }
    agent: AgentInput
    parts: Partial<Record<ExportPart, PartSize>>
    model: RequirementState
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

/** Reads the file without writing anything. */
export function inspectImport(file: File): Promise<ImportPlan> {
    const form = new FormData()
    form.append('file', file)
    return request<ImportPlan>('POST', '/agents/import/inspect', form)
}

/** Creates the agent from the file, all or nothing. Answers as creating an agent does. */
export function importAgent(file: File, choices: ImportChoices): Promise<AgentSaved> {
    const form = new FormData()
    form.append('file', file)
    form.append('choices', JSON.stringify(choices))
    return request<AgentSaved>('POST', '/agents/import', form)
}
