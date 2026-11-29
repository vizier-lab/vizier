import { AgentRow, AppRow, SectionHeading } from '@vizier/design'
import { useLocation, useNavigate } from 'react-router'
import { agentState, type Agent, type AgentHealth } from '../../api/endpoints/agents'
import { assetSrc } from '../../lib/fileUrls'
import { relativeTime } from '../../lib/format'
import { useApps } from '../../stores/apps'
import { useCapabilities } from '../../stores/capabilities'
import { useNav } from '../../stores/nav'
import { useSession } from '../../stores/session'
import { withNewAgent } from '../agents/NewAgentDialog'
import { appDetail, useRailList } from '../shell/useRailList'

type Props = {
    agents: Agent[]
    health: Record<string, AgentHealth>
}

/** A row's second line: how it is doing when that is news, else nothing beyond its state. */
function detailOf(h?: AgentHealth): string | undefined {
    if (h?.next_retry_at) return `retry ${relativeTime(h.next_retry_at)}`
    return undefined
}

/**
 * Home on a phone (spec 056): the agents, then the person's apps, each in the rail's order among
 * them (spec 072), with + for a new agent and for a new app on the side. No greeting and no
 * activity panel, and no borders: the agent the person was last on is marked.
 */
export function MobileHome({ agents, health }: Props) {
    const navigate = useNavigate()
    const { pathname, search } = useLocation()
    const can = useSession((s) => s.can)
    const lastAgent = useNav((s) => s.lastAgent)
    const mayAgent = can('all_agents:create')
    const appsOn = useCapabilities((s) => s.apps)
    const nameApp = useApps((s) => s.name)
    const { agents: agentRows, apps: appRows } = useRailList(agents)

    return (
        <div className="flex min-h-0 flex-1 flex-col gap-20 overflow-y-auto px-12 pt-8 pb-24">
            <section aria-label="Agents" className="flex flex-col gap-2">
                <SectionHeading
                    label="Agents"
                    className="px-4"
                    onAdd={mayAgent ? () => navigate(withNewAgent(`${pathname}${search}`)) : undefined}
                    addLabel="New agent"
                />
                {agentRows.map((entry) => (
                    <AgentRow
                        key={`agent:${entry.id}`}
                        agentId={entry.id}
                        name={entry.agent.name}
                        imageSrc={assetSrc(entry.agent.avatar_url)}
                        state={agentState(health[entry.id])}
                        detail={detailOf(health[entry.id])}
                        selected={entry.id === lastAgent}
                        className="rounded-lg"
                        href={`/${entry.id}/chat`}
                    />
                ))}
            </section>
            {appsOn && (
                <section aria-label="Apps" className="flex flex-col gap-2">
                    <SectionHeading label="Apps" className="px-4" onAdd={() => nameApp({ title: '' })} addLabel="New app" />
                    {appRows.map((entry) => (
                        <AppRow
                            key={`app:${entry.id}`}
                            name={entry.app.name}
                            icon={entry.app.icon}
                            detail={appDetail(entry.app)}
                            noDriver={!entry.app.driver}
                            count={entry.count}
                            className="rounded-lg"
                            href={`/apps/${entry.id}`}
                        />
                    ))}
                </section>
            )}
        </div>
    )
}
