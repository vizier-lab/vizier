import { AgentRow, AppRow, SlideOver } from '@vizier/design'
import { useNavigate } from 'react-router'
import { agentState } from '../../api/endpoints/agents'
import { detailsPath } from '../../lib/agentDetails'
import { assetSrc } from '../../lib/fileUrls'
import { useAgents } from '../../stores/agents'
import { useNav } from '../../stores/nav'
import { appDetail, useRailList } from './useRailList'

/**
 * The phone's agent switcher (spec 056), a bottom sheet from the agent's name in the top bar:
 * the agents and, in the rail's order among them, the person's apps (spec 072). Each agent row
 * has its own details button, which opens that agent's details without switching the chat
 * first. Creating an agent is Home's job, not this.
 */
export function AgentSwitcherSheet({ current }: { current?: string }) {
    const navigate = useNavigate()
    const open = useNav((s) => s.switcherOpen)
    const setOpen = useNav((s) => s.setSwitcherOpen)
    const { agents, health } = useAgents()
    const close = () => setOpen(false)
    const go = (href: string) => {
        close()
        navigate(href)
    }
    const list = useRailList(agents)
    const title = list.some((entry) => entry.kind === 'app') ? 'Agents and apps' : 'Agents'

    return (
        <SlideOver open={open} side="bottom" title="Switch agent" onClose={close}>
            <section aria-label={title} className="flex flex-col gap-2">
                <h3 className="px-4 pb-4 type-label uppercase text-faint">{title}</h3>
                {list.map((entry) =>
                    entry.kind === 'agent' ? (
                        <AgentRow
                            key={`agent:${entry.id}`}
                            agentId={entry.id}
                            name={entry.agent.name}
                            imageSrc={assetSrc(entry.agent.avatar_url)}
                            state={agentState(health[entry.id])}
                            selected={entry.id === current}
                            chevron={false}
                            className="rounded-lg"
                            onSelect={() => go(`/${entry.id}/chat`)}
                            onDetails={() => go(detailsPath(entry.id))}
                        />
                    ) : (
                        <AppRow
                            key={`app:${entry.id}`}
                            name={entry.app.name}
                            icon={entry.app.icon}
                            detail={appDetail(entry.app)}
                            noDriver={!entry.app.driver}
                            count={entry.count}
                            className="rounded-lg"
                            onSelect={() => go(`/apps/${entry.id}`)}
                        />
                    )
                )}
            </section>
        </SlideOver>
    )
}
