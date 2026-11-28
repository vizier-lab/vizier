import { Rail, UserMenu, type RailAgentPage, type RailCreateChoice, type RailItem } from '@vizier/design'
import { nanoid } from 'nanoid'
import { useState } from 'react'
import { useLocation, useNavigate } from 'react-router'
import { transport } from '../../api/transport'
import { agentState } from '../../api/endpoints/agents'
import { useAgents } from '../../stores/agents'
import { useNotifications } from '../../stores/notifications'
import { hasBothVariants, useAppearance } from '../../stores/appearance'
import { useSession } from '../../stores/session'
import { canManageSecrets, canViewArtifacts } from '../../lib/access'
import { assetSrc } from '../../lib/fileUrls'
import { appIdOf } from '../../lib/apps/draft'
import { arrange, type RailEntry } from '../../lib/apps/rail'
import { unreadByAgent, unreadByApp } from '../../lib/notifications'
import { useApps } from '../../stores/apps'
import { useCapabilities } from '../../stores/capabilities'
import { toast } from '../../stores/toasts'
import { pendingAgents } from '../../lib/pendingAgents'
import { read, write } from '../../lib/remember'
import { useMobile } from '../../lib/useMobile'
import { useNav } from '../../stores/nav'
import { newAgentOpen, withNewAgent } from '../agents/NewAgentDialog'
import { PAGE_PATH, pageOf, type ShellView } from './pages'

const ORDER_KEY = 'vizier.rail.order'

/** The narrow strip: Home, a tile for each agent and app, and at the foot the theme, settings and the person. */
export function ShellRail({ pathname, view, routeAgent }: { pathname: string; view: ShellView; routeAgent?: string }) {
    const navigate = useNavigate()
    const { search } = useLocation()
    const { user, signOut, can, canEditAgent } = useSession()
    // Only a theme with both variants has anything to switch between.
    const canSwitch = useAppearance((s) => hasBothVariants(s.paint))
    const toggleMode = useAppearance((s) => s.toggleMode)
    const { agents, health, creating, setups } = useAgents()
    const resetNotifications = useNotifications((s) => s.reset)
    const chats = useNotifications((s) => s.chats)
    const unread = unreadByAgent(chats)
    const appUnread = unreadByApp(chats)
    const appsOn = useCapabilities((s) => s.apps)
    const apps = useApps((s) => s.apps)
    const createApp = useApps((s) => s.create)
    const proposed = useApps((s) => s.proposed)
    const mobile = useMobile()
    const sidebarCollapsed = useNav((s) => s.sidebarCollapsed)
    const toggleSidebar = useNav((s) => s.toggleSidebar)
    const [order, setOrder] = useState<string[]>(() => read(ORDER_KEY, []))
    const mayAgent = can('all_agents:create')
    // A tile for each agent the server has and each of the person's apps, in the order this
    // browser last arranged them, then one busy tile for each agent still being created.
    const tiles: (RailEntry & { item: RailItem })[] = [
        ...agents.map((a) => ({
            kind: 'agent' as const,
            id: a.agent_id,
            item: {
                agentId: a.agent_id,
                imageSrc: assetSrc(a.avatar_url),
                name: a.name,
                state: agentState(health[a.agent_id]),
                href: `/${a.agent_id}/chat`,
                unread: unread[a.agent_id],
                // The same rules as the agent's own column and card.
                hiddenPages: [
                    ...(canViewArtifacts(a) ? [] : (['artifacts'] as const)),
                    ...(canManageSecrets(a) ? [] : (['secrets'] as const)),
                ],
                disabledPages: canEditAgent(a) ? [] : (['config'] as const),
            },
        })),
        ...(appsOn ? apps : []).map((a) => ({
            kind: 'app' as const,
            id: a.id,
            item: {
                kind: 'app' as const,
                appId: a.id,
                name: a.name,
                icon: a.icon,
                href: `/apps/${a.id}`,
                draft: a.draft,
                noDriver: !a.driver,
                // What the app counts, and the replies not read in its conversations.
                count: (a.badge ?? 0) + (appUnread[a.id] ?? 0) || undefined,
            },
        })),
    ]
    const page = pageOf(pathname)
    const createChoices: RailCreateChoice[] = [
        ...(mayAgent
            ? [
                  {
                      id: 'agent',
                      label: 'New agent',
                      hint: 'Its own memory, tools and chats',
                      icon: 'agent' as const,
                      onSelect: () => navigate(withNewAgent(`${pathname}${search}`)),
                  },
              ]
            : []),
        {
            id: 'app',
            label: 'New app',
            hint: 'Describe it, an agent builds it',
            icon: 'layout' as const,
            onSelect: () =>
                void createApp()
                    .then((app) => navigate(`/apps/${app.id}/${app.conversations.last_topic}`))
                    .catch((e: unknown) => toast.error("Couldn't start a new app", e instanceof Error ? e.message : undefined)),
        },
    ]
    const pending = pendingAgents(creating, setups, (id) => agents.some((a) => a.agent_id === id))
        .map((c) => ({
            agentId: c.agentId,
            name: c.name,
            state: 'starting' as const,
            href: `/${c.agentId}/chat`,
            pending: true,
        }))

    return (
        <Rail
            homeHref="/"
            homeActive={pathname === '/'}
            onReorder={(keys) => {
                setOrder(keys)
                write(ORDER_KEY, keys)
            }}
            items={[
                ...arrange(order, tiles).map((t) => t.item),
                ...pending,
                // Where a page being added would land (spec 071 frame B).
                ...(proposed
                    ? [{ kind: 'app' as const, appId: 'proposed', name: proposed.name, href: pathname, draft: true }]
                    : []),
            ]}
            activeAgentId={view === 'agent' ? routeAgent : undefined}
            activeAppId={view === 'app' ? (appIdOf(pathname) ?? undefined) : undefined}
            // With apps, the "+" offers what there is to make; without, it opens New agent, for
            // people who may create one (spec 064: no Workspace choice).
            {...(appsOn ? { createChoices } : mayAgent ? { addHref: withNewAgent(`${pathname}${search}`) } : {})}
            addActive={newAgentOpen(new URLSearchParams(search))}
            settingsHref="/settings/profile"
            settingsActive={view === 'settings'}
            onToggleTheme={canSwitch ? toggleMode : undefined}
            agentMenu={{
                activePage: page && page !== 'chat' ? page : undefined,
                onNew: (id) => navigate(`/${id}/chat/${nanoid(10)}`),
                onSelect: (id, p: RailAgentPage) => navigate(`/${id}${PAGE_PATH[p]}`),
            }}
            // Only an agent's column collapses, and a phone's drawer always shows it in full.
            sidebarToggle={
                !mobile && view === 'agent'
                    ? {
                          collapsed: sidebarCollapsed,
                          onToggle: toggleSidebar,
                          shortcut: /Mac|iPhone|iPad/.test(navigator.platform) ? '⌘B' : 'Ctrl B',
                      }
                    : undefined
            }
            user={
                // The desktop owner is signed in by opening the app: the design's Sign out is hidden.
                <div className={transport.authMode === 'desktop' ? 'contents [&_button[aria-label="Sign out"]]:hidden' : 'contents'}>
                <UserMenu
                    name={user?.username ?? ''}
                    role={user?.role_name}
                    collapsed
                    onOpenProfile={() => navigate('/settings/profile')}
                    onSignOut={() => {
                        signOut()
                        resetNotifications()
                        navigate('/login')
                    }}
                />
                </div>
            }
        />
    )
}
