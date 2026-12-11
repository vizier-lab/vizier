// The rail's two sections for a phone, which has no rail: the person's agents and their apps, each
// in the order they arranged them, with their folders. Without an arrangement, agents come by name.

import type { Agent } from '../../api/endpoints/agents'
import type { AppSummary } from '../../api/endpoints/apps'
import { arrange, type Entry } from '../../lib/rail/arrangement'
import { useApps } from '../../stores/apps'
import { useCapabilities } from '../../stores/capabilities'
import { useRail } from '../../stores/rail'
import { useNotifications } from '../../stores/notifications'
import { unreadByApp } from '../../lib/notifications'

export type RailAgentRow = { kind: 'agent'; id: string; agent: Agent }
export type RailAppRow = { kind: 'app'; id: string; app: AppSummary; count: number | undefined }

/** One place in a list: a row, or a folder of rows. */
export type RailListEntry<T> = { type: 'row'; row: T } | { type: 'folder'; id: string; rows: T[] }

/** A folder's name on a phone: what it holds, "3 agents". */
export const folderName = (kind: 'agent' | 'app', count: number) => `${count} ${kind}${count === 1 ? '' : 's'}`

/** The arrangement against the rows there are: what is gone drops out, what is new comes last. */
export function listEntries<T>(stored: Entry[] | undefined, rows: Map<string, T>): RailListEntry<T>[] {
    return arrange(stored, [...rows.keys()]).map((e) =>
        e.type === 'tile'
            ? { type: 'row', row: rows.get(e.id)! }
            : { type: 'folder', id: e.id, rows: e.tiles.map((id) => rows.get(id)!) },
    )
}

export function useRailList(agents: Agent[]): { agents: RailListEntry<RailAgentRow>[]; apps: RailListEntry<RailAppRow>[] } {
    const appsOn = useCapabilities((s) => s.apps)
    const apps = useApps((s) => s.apps)
    const unread = unreadByApp(useNotifications((s) => s.chats))
    const saved = useRail((s) => s.arrangement)

    const agentRows = new Map<string, RailAgentRow>(
        [...agents]
            .sort((a, b) => a.name.localeCompare(b.name))
            .map((agent) => [agent.agent_id, { kind: 'agent', id: agent.agent_id, agent }]),
    )
    const appRows = new Map<string, RailAppRow>(
        (appsOn ? apps : []).map((app) => [
            app.id,
            { kind: 'app', id: app.id, app, count: (app.badge ?? 0) + (unread[app.id] ?? 0) || undefined },
        ]),
    )
    return { agents: listEntries(saved?.agents, agentRows), apps: listEntries(saved?.apps, appRows) }
}

/** An app row's second line. */
export const appDetail = (app: AppSummary) =>
    app.draft ? 'draft' : app.driver ? `app · ${app.driver.name}` : 'no driver'
