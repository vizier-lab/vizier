import {
    AgentMenu,
    ContextSidebar,
    SidebarAgent,
    type EssentialPage,
    type MenuPage,
} from '@vizier/design'
import { useEffect } from 'react'
import { useLocation, useNavigate } from 'react-router'
import { agentState } from '../../api/endpoints/agents'
import { LEVEL_DESCRIPTION, LEVEL_LABEL, canViewTriggers, hiddenEssentialPages, hiddenMenuPages } from '../../lib/access'
import { assetSrc } from '../../lib/fileUrls'
import { relativeTime } from '../../lib/format'
import { useAgents } from '../../stores/agents'
import { useTriggers } from '../../stores/triggers'
import { ProjectSidebar } from '../projects/ProjectSidebar'
import { AgentConversations } from './AgentConversations'
import { PAGE_PATH, navPageOf, pageOf } from './pages'
import { useTodaySpend } from './useTodaySpend'

const ESSENTIAL = new Set<string>(['artifacts', 'tasks', 'triggers', 'connections', 'usage'])

/**
 * The agent's column: the agent card with its menu, Activity, the conversations, and Connections and Usage at the foot.
 * Everything here navigates; nothing here changes what a page shows.
 */
export function AgentSidebar({ agentId }: { agentId: string }) {
    const navigate = useNavigate()
    const { pathname } = useLocation()
    const { agents, health } = useAgents()
    const agent = agents.find((a) => a.agent_id === agentId)
    const state = agent ? agentState(health[agentId]) : 'stopped'
    const page = navPageOf(pageOf(pathname))
    const spend = useTodaySpend(agentId)

    // The badge beside Triggers: asked only of someone who may see them.
    const seesTriggers = !!agent && canViewTriggers(agent)
    const waiting = useTriggers((s) => s.summary[agentId]?.needs_person ?? 0)
    const refreshTriggers = useTriggers((s) => s.refresh)
    useEffect(() => {
        if (seesTriggers) void refreshTriggers(agentId)
    }, [agentId, seesTriggers, refreshTriggers])

    return (
        <ContextSidebar
            agent={
                <AgentMenu
                    trigger={
                        <SidebarAgent
                            agentId={agentId}
                            imageSrc={assetSrc(agent?.avatar_url)}
                            name={agent?.name ?? agentId}
                            state={state}
                            level={agent?.access ? (LEVEL_LABEL[agent.access.level] ?? undefined) : undefined}
                            levelDescription={agent?.access ? LEVEL_DESCRIPTION[agent.access.level] : undefined}
                            active={!!page && !ESSENTIAL.has(page) && page !== 'chat'}
                            detail={
                                health[agentId]?.next_retry_at
                                    ? `retry ${relativeTime(health[agentId].next_retry_at!)}`
                                    : undefined
                            }
                        />
                    }
                    active={page && !ESSENTIAL.has(page) && page !== 'chat' ? (page as MenuPage) : undefined}
                    hiddenPages={hiddenMenuPages(agent)}
                    onSelect={(p) => navigate(`/${agentId}${PAGE_PATH[p]}`)}
                />
            }
            active={page && ESSENTIAL.has(page) ? (page as EssentialPage) : undefined}
            hiddenPages={hiddenEssentialPages(agent)}
            counts={seesTriggers && waiting ? { triggers: { value: waiting, label: `${waiting} need you` } } : undefined}
            facts={spend ? { usage: spend } : undefined}
            hrefFor={(p) => `/${agentId}${PAGE_PATH[p]}`}
        >
            <ProjectSidebar agentId={agentId} />
            <AgentConversations agentId={agentId} />
        </ContextSidebar>
    )
}

