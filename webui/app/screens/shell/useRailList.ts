// The rail's two sections for a phone, which has no rail (spec 072 Story 7): the person's agents
// and their apps, each in the order they arranged them. Without an order, agents come by name.

import type { Agent } from '../../api/endpoints/agents'
import type { AppSummary } from '../../api/endpoints/apps'
import { arrange } from '../../lib/apps/rail'
import { useApps } from '../../stores/apps'
import { useCapabilities } from '../../stores/capabilities'
import { useRailOrder } from '../../stores/railOrder'
import { useNotifications } from '../../stores/notifications'
import { unreadByApp } from '../../lib/notifications'

export type RailAgentEntry = { kind: 'agent'; id: string; agent: Agent }
export type RailAppEntry = { kind: 'app'; id: string; app: AppSummary; count: number | undefined }

export function useRailList(agents: Agent[]): { agents: RailAgentEntry[]; apps: RailAppEntry[] } {
    const appsOn = useCapabilities((s) => s.apps)
    const apps = useApps((s) => s.apps)
    const unread = unreadByApp(useNotifications((s) => s.chats))
    const order = useRailOrder((s) => s.order)

    return {
        agents: arrange<RailAgentEntry>(
            order,
            [...agents]
                .sort((a, b) => a.name.localeCompare(b.name))
                .map((agent) => ({ kind: 'agent' as const, id: agent.agent_id, agent })),
        ),
        apps: arrange<RailAppEntry>(
            order,
            (appsOn ? apps : []).map((app) => ({
                kind: 'app' as const,
                id: app.id,
                app,
                count: (app.badge ?? 0) + (unread[app.id] ?? 0) || undefined,
            })),
        ),
    }
}

/** An app row's second line. */
export const appDetail = (app: AppSummary) =>
    app.draft ? 'draft' : app.driver ? `app · ${app.driver.name}` : 'no driver'
