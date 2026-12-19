import { transport } from '../transport'
import { api } from '../client'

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
