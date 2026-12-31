import { newTopicId } from '../../lib/newTopic'
import { Rail, UserMenu, type RailAgent, type RailApp, type RailAgentPage, type RailCreateChoice, type RailEntry, type RailGesture, type RailItem, type RailSection } from '@vizier/design'
import { useRef } from 'react'
import { openImport } from '../agents/openImport'
import { useImportDrop } from '../../lib/importDrop'
import { useLocation, useNavigate } from 'react-router'
import { transport } from '../../api/transport'
import { agentState } from '../../api/endpoints/agents'
import { useAgents } from '../../stores/agents'
import { useNotifications } from '../../stores/notifications'
import { hasBothVariants, useAppearance } from '../../stores/appearance'
import { useSession } from '../../stores/session'
import { hiddenEssentialPages, hiddenMenuPages } from '../../lib/access'
import { assetSrc } from '../../lib/fileUrls'
import { appIdOf } from '../../lib/apps/draft'
import { apply, arrange, type Entry } from '../../lib/rail/arrangement'
import { unreadByAgent, unreadByApp } from '../../lib/notifications'
import { useApps } from '../../stores/apps'
import { useCapabilities } from '../../stores/capabilities'
import { useNav } from '../../stores/nav'
import { useOmnisearch } from '../../stores/omnisearch'
import { useProjects } from '../../stores/projects'
import { useKeys } from '../../stores/shortcuts'
import { building, pendingAgents } from '../../lib/pendingAgents'
import { useRail } from '../../stores/rail'
import { newAgentOpen, withNewAgent } from '../agents/NewAgent'
import { PAGE_PATH, navPageOf, pageOf, type ShellView } from './pages'
import { useMenuAccounts } from '../accounts/menuAccounts'
import { activeAccount, useAccounts } from '../../stores/accounts'

/** The narrow strip: Home, a section of agent tiles, a section of app tiles, and at the foot the
 * theme, settings and the person. */
export function ShellRail({ pathname, view, routeAgent }: { pathname: string; view: ShellView; routeAgent?: string }) {
    const navigate = useNavigate()
    const { search } = useLocation()
    const { user, signOut, can } = useSession()
    // Only a theme with both variants has anything to switch between.
    const canSwitch = useAppearance((s) => hasBothVariants(s.paint))
    const toggleMode = useAppearance((s) => s.toggleMode)
    const { agents, health, creating, setups } = useAgents()
    const resetNotifications = useNotifications((s) => s.reset)
    const chats = useNotifications((s) => s.chats)
    const unread = unreadByAgent(chats)
    const appUnread = unreadByApp(chats)
    const appsOn = useCapabilities((s) => s.apps)
    const searching = useOmnisearch((s) => s.open)
    const setSearching = useOmnisearch((s) => s.setOpen)
    const sidebarCollapsed = useNav((s) => s.sidebarCollapsed)
    const toggleSidebar = useNav((s) => s.toggleSidebar)
    const sidebarKeys = useKeys('toggle-sidebar')
    const searchKeys = useKeys('search')
    const themeKeys = useKeys('switch-theme')
    const settingsKeys = useKeys('open-settings')
    const apps = useApps((s) => s.apps)
    const projectsOn = useProjects((s) => s.available)
    const lastAgent = useNav((s) => s.lastAgent)
    const projectAgent = routeAgent ?? agents.find((a) => a.agent_id === lastAgent)?.agent_id ?? agents[0]?.agent_id
    const nameApp = useApps((s) => s.name)
    // A page being added: the rail shows where it would land.
    const proposed = useApps((s) => (s.naming?.page ? s.naming.title : null))
    const saved = useRail((s) => s.arrangement)
    const railLoaded = useRail((s) => s.loaded)
    const openFolders = useRail((s) => s.open)
    const toggleFolder = useRail((s) => s.toggleFolder)
    const mayAgent = can('agents:create')
    const receiving = useImportDrop((s) => s.held?.over === 'rail')
    const pending = pendingAgents(creating, setups, (id) => agents.some((a) => a.agent_id === id))

    // The rail's two sections: the agents the server has, then one busy tile for each agent still
    // being created; the person's apps, then the tile for a page being added.
    const agentTiles: { id: string; item: RailAgent }[] = [
        ...agents.map((a) => ({
            id: a.agent_id,
            item: {
                agentId: a.agent_id,
                imageSrc: assetSrc(a.avatar_url),
                name: a.name,
                state: agentState(health[a.agent_id]),
                href: `/${a.agent_id}/chat`,
                busy: !!setups[a.agent_id] && building(setups[a.agent_id]),
                unread: unread[a.agent_id],
                // The same rules as the agent's own column and card.
                hiddenPages: [...hiddenEssentialPages(a), ...hiddenMenuPages(a)],
            },
        })),
        ...pending.map((c) => ({
            id: c.agentId,
            item: {
                agentId: c.agentId,
                name: c.name,
                state: 'starting' as const,
                href: `/${c.agentId}/chat`,
                pending: true,
            },
        })),
    ]
    const appTiles: { id: string; item: RailApp }[] = [
        ...(appsOn ? apps : []).map((a) => ({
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

    // Where a page being added would land (spec 072 frame B): after everything, never saved.
    const proposedTile: RailApp | null =
        proposed !== null ? { kind: 'app', appId: 'proposed', name: proposed, href: pathname, draft: true } : null

    // What is saved against what there is now: a tile that is gone drops out, a new one comes last.
    const agentEntries = arrange(saved?.agents, agentTiles.map((t) => t.id))
    const appEntries = arrange(saved?.apps, appTiles.map((t) => t.id))
    const shown = (entries: Entry[], tiles: { id: string; item: RailItem }[]): RailEntry[] => {
        const by = new Map(tiles.map((t) => [t.id, t.item]))
        return entries.map((e) =>
            e.type === 'tile'
                ? { type: 'tile', item: by.get(e.id)! }
                : { type: 'folder', id: e.id, tiles: e.tiles.map((id) => by.get(id)!), open: openFolders.includes(e.id) },
        )
    }
    const railAgents: RailEntry[] = railLoaded ? shown(agentEntries, agentTiles) : []
    const railApps: RailEntry[] = railLoaded
        ? [...shown(appEntries, appTiles), ...(proposedTile ? [{ type: 'tile' as const, item: proposedTile }] : [])]
        : []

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
                  {
                      id: 'import',
                      label: 'Import agent',
                      hint: 'From a file exported from Vizier',
                      icon: 'upload' as const,
                      onSelect: () => picker.current?.click(),
                  },
              ]
            : []),
        ...(appsOn
            ? [
                  {
                      id: 'app',
                      label: 'New app',
                      hint: 'Describe it, an agent builds it',
                      icon: 'layout' as const,
                      onSelect: () => nameApp({ title: '' }),
                  },
              ]
            : []),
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

    const picker = useRef<HTMLInputElement>(null)
    const picked = (file: File | undefined) => {
        if (file) openImport(file, navigate)
    }

    // What a drag, a key press or a menu asked for, applied to the section and saved. The tile of a
    // page being added has no place yet, so it takes no part.
    const onArrange = (section: RailSection, gesture: RailGesture) => {
        const keys = 'folder' in gesture ? [] : [gesture.key, 'target' in gesture ? gesture.target : '']
        if (keys.includes('app:proposed')) return
        const current = section === 'agents' ? agentEntries : appEntries
        const next = apply(current, gesture, () => newTopicId())
        if (next !== current) useRail.getState().apply(section, next)
    }

    return (
        <>
            <input
                ref={picker}
                type="file"
                hidden
                accept=".vz,.Vizierfile,Vizierfile"
                onChange={(e) => {
                    const file = e.target.files?.[0]
                    e.target.value = ''
                    void picked(file)
                }}
            />
            <Rail
                data-imports=""
                receiving={receiving}
                homeHref="/"
                homeActive={pathname === '/'}
                onArrange={onArrange}
                onToggleFolder={toggleFolder}
                agents={railAgents}
                apps={railApps}
                activeAgentId={view === 'agent' ? routeAgent : undefined}
                activeAppId={view === 'app' ? (appIdOf(pathname) ?? undefined) : undefined}
                // The "+" offers what there is to make: an agent, an imported one, and with apps an app.
                {...(createChoices.length ? { createChoices } : {})}
                addActive={newAgentOpen(new URLSearchParams(search))}
                settingsHref="/settings/profile"
                settingsActive={view === 'settings'}
                onSearch={() => setSearching(true)}
                searchActive={searching}
                shortcuts={{ search: searchKeys, theme: themeKeys, settings: settingsKeys }}
                // Only an agent's column shuts.
                sidebarToggle={
                    view === 'agent'
                        ? { collapsed: sidebarCollapsed, onToggle: toggleSidebar, shortcut: sidebarKeys }
                        : undefined
                }
                onToggleTheme={canSwitch ? toggleMode : undefined}
                agentMenu={{
                    activePage: (() => {
                        const p = navPageOf(page)
                        return p && p !== 'chat' ? p : undefined
                    })(),
                    onNew: (id) => navigate(`/${id}/chat/${newTopicId()}`),
                    onSelect: (id, p: RailAgentPage) => navigate(`/${id}${PAGE_PATH[p]}`),
                }}
                user={
                    <RailUserMenu
                        name={user?.username ?? ''}
                        role={user?.role_name}
                        // The desktop owner is signed in by opening the app: there is nothing to sign out of.
                        onSignOut={
                            transport.authMode === 'desktop'
                                ? undefined
                                : () => {
                                      signOut()
                                      resetNotifications()
                                      useRail.getState().reset()
                                      if (transport.authMode === 'http') navigate('/login')
                                  }
                        }
                    />
                }
            />
        </>
    )
}

/** The rail's avatar; in the desktop app it also switches accounts. */
function RailUserMenu({ name, role, onSignOut }: { name: string; role?: string; onSignOut?: () => void }) {
    const menu = useMenuAccounts()
    const active = useAccounts((s) => activeAccount(s))
    return (
        <UserMenu
            name={name}
            role={role}
            collapsed
            accounts={menu ?? undefined}
            onSignOut={onSignOut}
            signOutLabel={active?.kind === 'server' ? `Sign out of ${active.label}` : undefined}
        />
    )
}
