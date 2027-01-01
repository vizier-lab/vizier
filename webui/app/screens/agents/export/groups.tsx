import { Icon, IntegrationLogo, type IconName, type PickItem } from '@vizier/design'
import type { ExportPart, ExportSummary, PartSize } from '../../../api/endpoints/agentFile'
import { EXPORT_PARTS, sharedNames, timingOf, type ExportGroup } from '../../../lib/exportChoice'
import { bytes, count } from '../../../lib/format'

/** How each group is called on the export and import pages. */
export const GROUPS: Record<ExportGroup, { title: string; noun: [string, string] }> = {
    channel: { title: 'Channels', noun: ['channel', 'channels'] },
    addon: { title: 'Addons', noun: ['addon', 'addons'] },
    mcp: { title: 'MCP servers', noun: ['MCP server', 'MCP servers'] },
    schedules: { title: 'Schedules', noun: ['schedule', 'schedules'] },
    triggers: { title: 'Triggers', noun: ['trigger', 'triggers'] },
}

const many = (n: number, one: string, more = `${one}s`) => `${count(n)} ${n === 1 ? one : more}`

export const PARTS: Record<ExportPart, { name: string; icon: IconName; says: (size: PartSize) => string }> = {
    memories: { name: 'Memories', icon: 'memory', says: (s) => many(s.count, 'document') },
    journal: { name: 'Learning journal', icon: 'notebook-pen', says: (s) => many(s.count, 'entry', 'entries') },
    artifacts: { name: 'Artifacts', icon: 'folder', says: (s) => (s.count ? `${many(s.count, 'file')}, ${bytes(s.bytes)}` : 'No files') },
    history: { name: 'Chat history', icon: 'chat', says: (s) => many(s.count, 'conversation') + (s.bytes ? `, ${bytes(s.bytes)} with files` : '') },
}

/** What the agent gathered, as rows to pick from. */
export function partItems(summary: ExportSummary): PickItem[] {
    return EXPORT_PARTS.map((part) => {
        const blocked = part === 'history' && !summary.history_allowed
        return {
            id: part,
            name: PARTS[part].name,
            lead: <Icon name={PARTS[part].icon} />,
            detail: blocked ? 'Your role can’t share conversations' : PARTS[part].says(summary.parts[part] ?? { count: 0, bytes: 0 }),
            blocked,
        }
    })
}

/** Said wherever chat history is going along with what others wrote in it. */
export const othersNote = (agentName: string, others: number) =>
    `Includes what ${many(others, 'other person', 'other people')} wrote to ${agentName}. Anyone with the file can read it.`

export const SERVER_KEYS_NOTE = 'A key typed into an MCP server’s arguments or address counts as a setting and goes along. Check those first.'

type Item = { id: string; name: string; kind?: string | null; schedule?: { cron: string } | { at: string } | null; /** Why it can't be included. */ blocked?: string }

const capital = (s: string) => s.charAt(0).toUpperCase() + s.slice(1)

/** A group's items as rows to pick from. Two with one name show what tells them apart. */
export function pickItems(group: ExportGroup, items: Item[], kindName?: (kind: string) => string | undefined): PickItem[] {
    const shared = sharedNames(items)
    return items.map((item) => {
        const connection = group === 'channel' || group === 'addon' || group === 'mcp'
        const kind = item.kind ?? undefined
        const named = connection && group !== 'mcp' && kind ? kindName?.(kind) : undefined
        const tell = shared.has(item.name) ? item.id : undefined
        return {
            id: item.id,
            name: item.name,
            lead: connection && kind ? <IntegrationLogo kind={kind} size={24} /> : undefined,
            detail: item.blocked ?? tell ?? (named && named !== item.name ? named : undefined),
            fact: group === 'schedules' ? timingOf(item.schedule) : group === 'triggers' && kind ? capital(kind) : undefined,
            blocked: !!item.blocked,
        }
    })
}
