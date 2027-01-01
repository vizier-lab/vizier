import { newTopicId } from '../lib/newTopic'
import { useEffect } from 'react'
import { useSidebarView } from '../screens/apps/AppSidebarPane'
import { useAppSidebar } from '../stores/appSidebar'
import { useLocation, useNavigate } from 'react-router'
import { isDesktop } from '../api/transport'
import { allows, canEditAgent, canManageTasks, canManageTriggers, canWriteMemory } from '../lib/access'
import { useShortcutKeys } from '../lib/shortcuts/useShortcutKeys'
import { withNewAgent } from '../screens/agents/NewAgent'
import type { ShellView } from '../screens/shell/pages'
import { useAction } from '../stores/actions'
import { useAgents } from '../stores/agents'
import { hasBothVariants, useAppearance } from '../stores/appearance'
import { useApps } from '../stores/apps'
import { useCapabilities } from '../stores/capabilities'
import { useCompanion } from '../stores/companion'
import { useNav } from '../stores/nav'
import { useNotifications } from '../stores/notifications'
import { useOmnisearch } from '../stores/omnisearch'
import { useSession } from '../stores/session'
import { useShortcuts } from '../stores/shortcuts'

/** What can be done from any page, and with the agent on screen. The chat and the editors offer their own. */
export function useAppActions({ agentId, view, mobile }: { agentId?: string; view: ShellView; mobile: boolean }) {
    useShortcutKeys()
    useEffect(() => void useShortcuts.getState().load(), [])

    const navigate = useNavigate()
    const { pathname, search } = useLocation()
    const agents = useAgents((s) => s.agents)
    const agent = agents.find((a) => a.agent_id === agentId)
    const can = useSession((s) => s.can)
    const appsOn = useCapabilities((s) => s.apps)
    const canSwitchTheme = useAppearance((s) => hasBothVariants(s.paint))
    const collapsed = useNav((s) => s.sidebarCollapsed)
    const appId = view === 'app' ? pathname.split('/')[2] : undefined
    const appSidebar = useSidebarView(appId)
    const { setOpen, pickAgent } = useOmnisearch.getState()

    useAction('search', { run: () => setOpen(!useOmnisearch.getState().open) })
    useAction('new-chat-with', agents.some((a) => allows(a, 'chat')) && { detail: 'pick an agent', run: () => pickAgent('chat') })
    useAction('create-agent', can('agents:create') && { run: () => navigate(withNewAgent(pathname + search)) })
    useAction('new-app', appsOn && { run: () => useApps.getState().name({ title: '' }) })
    const appToggle = !mobile && !!appSidebar.description && !appSidebar.cramped
    useAction(
        'toggle-sidebar',
        !mobile && view === 'agent'
            ? { title: collapsed ? 'Show the sidebar' : 'Hide the sidebar', run: () => useNav.getState().toggleSidebar() }
            : appToggle && { title: appSidebar.open ? 'Hide the sidebar' : 'Show the sidebar', run: () => useAppSidebar.getState().toggle(appId!) }
    )
    useAction('mark-read', { run: () => void useNotifications.getState().markAll() })
    useAction('switch-theme', canSwitchTheme && { run: () => useAppearance.getState().toggleMode() })
    useAction('open-settings', { run: () => navigate('/settings/profile') })
    useAction('see-shortcuts', { run: () => navigate('/settings/shortcuts') })
    useAction('create-api-key', can('settings:api_keys') && { run: () => navigate('/settings/api-keys?new=1') })

    // The agent's own conversation on screen goes into the island; without one, the person says whose.
    const topicId = search.includes('channel=') ? undefined : /^\/[^/]+\/chat\/([^/]+)$/.exec(pathname)?.[1]
    const here = agentId && topicId && allows(agent, 'chat') ? { agentId, topicId: decodeURIComponent(topicId) } : null
    useAction(
        'open-companion',
        isDesktop && {
            detail: here ? undefined : 'pick an agent',
            run: () => (here ? void useCompanion.getState().open(here.agentId, here.topicId) : pickAgent('companion')),
        }
    )

    const go = (path: string) => () => navigate(`/${agentId}${path}`)
    const name = agent?.name
    useAction('new-chat', allows(agent, 'chat') && { title: `New chat with ${name}`, run: () => go(`/chat/${newTopicId()}`)() })
    useAction('new-schedule', canManageTasks(agent) && { title: `New schedule for ${name}`, run: go('/tasks/new/edit') })
    useAction('new-trigger', canManageTriggers(agent) && { title: `New trigger for ${name}`, run: go('/triggers/new/edit') })
    useAction('new-skill', canWriteMemory(agent) && { title: `New skill for ${name}`, run: go('/skills/new/edit?scope=agent') })
    // The Config page offers its own once it is open, so the dialog opens there without leaving it.
    useAction('export-agent', canEditAgent(agent) && { title: `Export ${name}…`, run: go('/export') })
}
