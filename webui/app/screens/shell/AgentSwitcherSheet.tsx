import { AgentRow, AppRow, RailFolderRow, SlideOver } from '@vizier/design'
import { useNavigate } from 'react-router'
import { agentState } from '../../api/endpoints/agents'
import { detailsPath } from '../../lib/agentDetails'
import { assetSrc } from '../../lib/fileUrls'
import { useAgents } from '../../stores/agents'
import { useNav } from '../../stores/nav'
import { useRail } from '../../stores/rail'
import { unreadByAgent } from '../../lib/notifications'
import { useNotifications } from '../../stores/notifications'
import { appDetail, folderName, useRailList, type RailAgentRow, type RailAppRow } from './useRailList'

/**
 * The phone's agent switcher, a bottom sheet from the agent's name in the top bar: the
 * agents, then the person's apps, each in the rail's order among them. Each agent row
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
    const { agents: agentRows, apps: appRows } = useRailList(agents)
    const openFolders = useRail((s) => s.open)
    const toggleFolder = useRail((s) => s.toggleFolder)
    const agentUnread = unreadByAgent(useNotifications((s) => s.chats))

    const agentRow = (entry: RailAgentRow) => (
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
    )
    const appRow = (entry: RailAppRow) => (
        <AppRow
            key={`app:${entry.id}`}
            name={entry.app.name}
            icon={entry.app.icon}
            picture={entry.app.picture}
            detail={appDetail(entry.app)}
            noDriver={!entry.app.driver}
            count={entry.count}
            className="rounded-lg"
            onSelect={() => go(`/apps/${entry.id}`)}
        />
    )

    return (
        <SlideOver open={open} side="bottom" title="Switch agent" onClose={close}>
            <section aria-label="Agents" className="flex flex-col gap-2">
                <h3 className="px-4 pb-4 type-label uppercase text-faint">Agents</h3>
                {agentRows.map((e) =>
                    e.type === 'row' ? (
                        agentRow(e.row)
                    ) : (
                        <RailFolderRow
                            key={`folder:${e.id}`}
                            label={folderName('agent', e.rows.length)}
                            count={e.rows.reduce((n, r) => n + (agentUnread[r.id] ?? 0), 0)}
                            open={openFolders.includes(e.id)}
                            onToggle={() => toggleFolder(e.id)}
                        >
                            {e.rows.map(agentRow)}
                        </RailFolderRow>
                    ),
                )}
            </section>
            {appRows.length > 0 && (
                <section aria-label="Apps" className="flex flex-col gap-2">
                    <h3 className="px-4 pb-4 type-label uppercase text-faint">Apps</h3>
                    {appRows.map((e) =>
                        e.type === 'row' ? (
                            appRow(e.row)
                        ) : (
                            <RailFolderRow
                                key={`folder:${e.id}`}
                                label={folderName('app', e.rows.length)}
                                count={e.rows.reduce((n, r) => n + (r.count ?? 0), 0)}
                                open={openFolders.includes(e.id)}
                                onToggle={() => toggleFolder(e.id)}
                            >
                                {e.rows.map(appRow)}
                            </RailFolderRow>
                        ),
                    )}
                </section>
            )}
        </SlideOver>
    )
}
