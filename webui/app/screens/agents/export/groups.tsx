import { type PickItem } from '@vizier/design'
import { sharedNames, timingOf, type ExportGroup } from '../../../lib/exportChoice'
import { KindLogo } from '../../integrations/KindLogo'

/** How each group is called on the export and import pages. */
export const GROUPS: Record<ExportGroup, { title: string; noun: [string, string] }> = {
    channel: { title: 'Channels', noun: ['channel', 'channels'] },
    addon: { title: 'Addons', noun: ['addon', 'addons'] },
    mcp: { title: 'MCP servers', noun: ['MCP server', 'MCP servers'] },
    schedules: { title: 'Schedules', noun: ['schedule', 'schedules'] },
    triggers: { title: 'Triggers', noun: ['trigger', 'triggers'] },
}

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
            lead: connection && kind ? <KindLogo kind={kind} /> : undefined,
            detail: item.blocked ?? tell ?? (named && named !== item.name ? named : undefined),
            fact: group === 'schedules' ? timingOf(item.schedule) : group === 'triggers' && kind ? capital(kind) : undefined,
            blocked: !!item.blocked,
        }
    })
}
