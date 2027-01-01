import type { RailCreateChoice } from '@vizier/design'
import { useLocation, useNavigate } from 'react-router'
import { useAgents } from '../../stores/agents'
import { useApps } from '../../stores/apps'
import { useCapabilities } from '../../stores/capabilities'
import { useNav } from '../../stores/nav'
import { useProjects } from '../../stores/projects'
import { useSession } from '../../stores/session'
import { withNewAgent } from '../agents/NewAgent'

/** What there is to make here, for the rail's "+" and a phone's "New". */
export function useCreateChoices(routeAgent?: string): RailCreateChoice[] {
    const navigate = useNavigate()
    const { pathname, search } = useLocation()
    const agents = useAgents((s) => s.agents)
    const mayAgent = useSession((s) => s.can('agents:create'))
    const appsOn = useCapabilities((s) => s.apps)
    const nameApp = useApps((s) => s.name)
    const projectsOn = useProjects((s) => s.available)
    const lastAgent = useNav((s) => s.lastAgent)
    const projectAgent = routeAgent ?? agents.find((a) => a.agent_id === lastAgent)?.agent_id ?? agents[0]?.agent_id
    return [
        ...(mayAgent
            ? [{ id: 'agent', label: 'New agent', hint: 'Its own memory, tools and chats', icon: 'agent' as const, onSelect: () => navigate(withNewAgent(`${pathname}${search}`)) }]
            : []),
        ...(appsOn ? [{ id: 'app', label: 'New app', hint: 'Describe it, an agent builds it', icon: 'layout' as const, onSelect: () => nameApp({ title: '' }) }] : []),
        ...(projectsOn && projectAgent
            ? [
                  {
                      id: 'project',
                      label: 'Open a project',
                      hint: `A folder for ${agents.find((a) => a.agent_id === projectAgent)?.name ?? projectAgent} to work in`,
                      icon: 'folder' as const,
                      onSelect: () => useProjects.getState().askToOpen(projectAgent),
                  },
              ]
            : []),
    ]
}
