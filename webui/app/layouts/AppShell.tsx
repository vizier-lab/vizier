import { Button, MobileTopBar, ShellFrame, SigilProfilesProvider } from '@vizier/design'
import { useEffect, useMemo, useState, type MouseEvent } from 'react'
import { Outlet, useLocation, useMatches, useNavigate, useParams } from 'react-router'
import { motion } from 'motion/react'
import { motionDurations, motionEases } from '@vizier/design'
import { useMobile } from '../lib/useMobile'
import { useNav } from '../stores/nav'
import { useAgents } from '../stores/agents'
import { useConnectivity } from '../stores/connectivity'
import { useApps } from '../stores/apps'
import { useCapabilities } from '../stores/capabilities'
import { useRail } from '../stores/rail'
import { useNotifications } from '../stores/notifications'
import { NotificationsPopup } from '../screens/notifications/NotificationsPopup'
import { NotificationsBell } from '../screens/shared/NotificationsBell'
import { NotificationToasts } from '../screens/shared/NotificationToasts'
import { Verifier } from '../screens/chat/client/Verifier'
import { ConnectionBanner } from '../screens/shared/ConnectionBanner'
import { NewAgent } from '../screens/agents/NewAgent'
import { NameApp } from '../screens/apps/NameApp'
import { SettingsSidebar } from '../screens/settings/SettingsSidebar'
import { AgentSidebar } from '../screens/shell/AgentSidebar'
import { viewOf } from '../screens/shell/pages'
import { ShellRail } from '../screens/shell/ShellRail'
import { MobileNavDrawer } from '../screens/shell/MobileNavDrawer'
import { AgentSwitcherSheet } from '../screens/shell/AgentSwitcherSheet'
import { detailsPath } from '../lib/agentDetails'
import { useSession } from '../stores/session'
import { useOmnisearch } from '../stores/omnisearch'
import { transport } from '../api/transport'
import { Omnisearch } from '../screens/search/Omnisearch'
import { pageHits } from '../screens/search/pages'
import { useRecordRecent } from '../screens/search/useRecordRecent'
import { getInstanceZone } from '../api/endpoints/timezone'
import { SideInsetContext, useSideInset } from '../lib/sideInset'
import { setInstanceZone } from '../lib/timezone'
import { faceProfiles } from '../lib/faces'
import { ToastRegion } from './ToastRegion'
import { SidebarToggleContext } from '../screens/shell/sidebarToggle'

/**
 * Every sigil in the app draws the profile its owner chose, whichever screen it is on. They read it
 * from this one place by agent id, so no call site passes a profile down.
 */
export default function AppShell() {
    const agents = useAgents((s) => s.agents)
    const profiles = useMemo(() => faceProfiles(agents), [agents])
    return (
        <SigilProfilesProvider profiles={profiles}>
            <Shell />
        </SigilProfilesProvider>
    )
}

function Shell() {
    const navigate = useNavigate()
    const { pathname } = useLocation()
    const params = useParams()
    const matches = useMatches()
    const { can } = useSession()
    const start = useAgents((s) => s.start)
    const agents = useAgents((s) => s.agents)
    const mobile = useMobile()
    const installed = useInstalledIOS()

    // iOS scrolls the page up to keep a focused field above the keyboard, and leaves it there when
    // the keyboard goes away, so the whole shell sits a little high. Put the page back once focus
    // has left every field.
    useEffect(() => {
        if (!mobile) return
        let timer: number | undefined
        const settle = () => {
            window.clearTimeout(timer)
            timer = window.setTimeout(() => {
                const el = document.activeElement
                const typing = el instanceof HTMLElement && (el.isContentEditable || /^(INPUT|TEXTAREA|SELECT)$/.test(el.tagName))
                if (!typing && (window.scrollY || window.visualViewport?.offsetTop)) window.scrollTo(0, 0)
            }, 150)
        }
        window.addEventListener('focusout', settle)
        window.visualViewport?.addEventListener('resize', settle)
        return () => {
            window.clearTimeout(timer)
            window.removeEventListener('focusout', settle)
            window.visualViewport?.removeEventListener('resize', settle)
        }
    }, [mobile])
    const setNavOpen = useNav((s) => s.setOpen)
    const sidebarCollapsed = useNav((s) => s.sidebarCollapsed)
    const toggleSidebar = useNav((s) => s.toggleSidebar)
    const sideWidth = useNav((s) => s.sideWidth)
    const setSideWidth = useNav((s) => s.setSideWidth)
    const inset = useSideInset()
    const resetNotifications = useNotifications((s) => s.reset)
    const setViewing = useNotifications((s) => s.setViewing)
    const setSwitcherOpen = useNav((s) => s.setSwitcherOpen)
    const lastAgent = useNav((s) => s.lastAgent)
    const setLastAgent = useNav((s) => s.setLastAgent)
    // Times are drawn in the instance's zone, so the pages wait for it. If it can't be read they
    // carry on in the browser's zone rather than show nothing.
    const [zoneKnown, setZoneKnown] = useState(false)
    useEffect(() => {
        getInstanceZone()
            .then(setInstanceZone)
            .catch((e) => console.warn("Couldn't read the instance's timezone; using the browser's", e))
            .finally(() => setZoneKnown(true))
    }, [])

    useEffect(() => start(), [start])
    // Apps are shown only where the instance has them.
    const appsOn = useCapabilities((s) => s.apps)
    useEffect(() => void useCapabilities.getState().load(), [])
    // Whose rail it is is the signed-in person's; it is asked for again when they change.
    useEffect(() => void useRail.getState().load(), [])
    useEffect(() => {
        if (appsOn) return useApps.getState().start()
    }, [appsOn])
    // What the browser says about the connection; `ConnectionBanner` shows it, under each header.
    useEffect(() => {
        const update = () => useConnectivity.getState().setOffline(!navigator.onLine)
        update()
        window.addEventListener('online', update)
        window.addEventListener('offline', update)
        return () => {
            window.removeEventListener('online', update)
            window.removeEventListener('offline', update)
        }
    }, [])
    // A fresh session starts from zero, then the badge is kept current by the inbox stream.
    useEffect(() => {
        resetNotifications()
        return useNotifications.getState().start()
    }, [resetNotifications])
    // A reply to the conversation on screen is read on arrival, not toasted.
    useEffect(() => setViewing(pathname), [pathname, setViewing])
    // Choosing a page closes the drawer and the agent switcher.
    useEffect(() => {
        setNavOpen(false)
        setSwitcherOpen(false)
    }, [pathname, setNavOpen, setSwitcherOpen])
    // A chat brings its own top bar, which has the topic and the agent's status.
    const ownsTopBar = /^\/[^/]+\/chat(\/|$)/.test(pathname)

    const routeAgent =
        params.agentId && params.agentId !== 'settings' && params.agentId !== 'agents'
            ? params.agentId
            : undefined
    const view = viewOf(pathname, routeAgent)
    // A phone keeps the last agent (the drawer's Chat, the mark on Home) while you are on Home or Settings.
    useEffect(() => {
        if (routeAgent) setLastAgent(routeAgent)
    }, [routeAgent, setLastAgent])
    // Ctrl B (or ⌘B) shuts the agent column. A rich text editor keeps the key for bold.
    useEffect(() => {
        if (mobile || view !== 'agent') return
        const on = (e: KeyboardEvent) => {
            if (!(e.ctrlKey || e.metaKey) || e.shiftKey || e.altKey || e.key.toLowerCase() !== 'b') return
            if (e.defaultPrevented || (e.target as HTMLElement | null)?.isContentEditable) return
            e.preventDefault()
            toggleSidebar()
        }
        window.addEventListener('keydown', on)
        return () => window.removeEventListener('keydown', on)
    }, [mobile, view, toggleSidebar])
    const sidebarToggle = useMemo(
        () => ({ collapsed: sidebarCollapsed, onToggle: toggleSidebar, shortcut: /Mac|iPhone|iPad/.test(navigator.platform) ? '⌘B' : 'Ctrl B' }),
        [sidebarCollapsed, toggleSidebar]
    )

    // Ctrl K (or ⌘K) opens search from anywhere, and shuts it; another dialog keeps the keys.
    const setSearchOpen = useOmnisearch((s) => s.setOpen)
    useEffect(() => {
        const on = (e: KeyboardEvent) => {
            if (!(e.ctrlKey || e.metaKey) || e.shiftKey || e.altKey || e.key.toLowerCase() !== 'k' || e.defaultPrevented) return
            const open = useOmnisearch.getState().open
            if (!open && document.querySelector('dialog:modal')) return
            e.preventDefault()
            setSearchOpen(!open)
        }
        window.addEventListener('keydown', on)
        return () => window.removeEventListener('keydown', on)
    }, [setSearchOpen])
    // Leaving a page by any other way shuts it too.
    useEffect(() => setSearchOpen(false), [pathname, setSearchOpen])
    // A page opened by any route is one of the person's recent places.
    const visited = pageHits([], { can, desktop: transport.authMode === 'desktop' }, agents.filter((a) => a.agent_id === routeAgent)).find((p) => p.href === pathname)
    useRecordRecent(visited ? { href: visited.href, title: visited.title, kind: 'page', agentId: visited.agentId, place: visited.place } : null)

    // Which screen is showing, rather than which URL: a screen keeps its
    // identity while its parameters change, so switching conversation or
    // document doesn't re-animate the app around it.
    const screen = matches[matches.length - 1]?.id ?? pathname
    // The settings pages share one frame: moving between them must not
    // re-animate the menu beside them.
    const routeKey = pathname.startsWith('/settings') ? 'settings' : screen

    // The shell's anchors are plain hrefs; take them over so a click doesn't reload the app.
    const onClick = (e: MouseEvent) => {
        if (e.defaultPrevented || e.button !== 0 || e.metaKey || e.ctrlKey || e.shiftKey) return
        const a = (e.target as HTMLElement).closest('a')
        const href = a?.getAttribute('href')
        if (!a || !href?.startsWith('/') || a.target === '_blank') return
        e.preventDefault()
        navigate(href)
    }

    const admin = can('settings:providers') || can('users:manage') || can('roles:manage')
    const settingsPage = pathname.split('/')[2] ?? 'profile'
    const sidebar =
        view === 'agent' && routeAgent ? (
            <AgentSidebar agentId={routeAgent} />
        ) : view === 'settings' ? (
            <SettingsSidebar active={settingsPage} admin={admin} />
        ) : undefined
    const sidebarKey = view === 'agent' ? `agent:${routeAgent}` : view

    // A new screen settles into place: it dims and lifts a
    // little, it doesn't slide in from nowhere.
    const page = (
        <motion.div
            key={routeKey}
            className="flex min-h-0 min-w-0 flex-1 flex-col"
            initial={{ opacity: 0.7, y: 2 }}
            animate={{
                opacity: 1,
                y: 0,
                transition: { duration: motionDurations.base, ease: motionEases.arrive },
            }}
        >
            {zoneKnown && <Outlet />}
        </motion.div>
    )

    if (mobile) {
        const agentName = routeAgent ? (agents.find((a) => a.agent_id === routeAgent)?.name ?? routeAgent) : undefined
        const onDetails = !!routeAgent && pathname === detailsPath(routeAgent)
        // Inside an agent the bar goes back up (a page to the agent's details, the details to its
        // chat); everywhere else it opens the menu.
        const bar =
            view === 'agent' && routeAgent
                ? onDetails
                    ? { onBack: () => navigate(`/${routeAgent}/chat`), backLabel: `Back to ${agentName}'s chat`, title: 'Agent' }
                    : { onBack: () => navigate(detailsPath(routeAgent)), backLabel: `Back to ${agentName}`, title: agentName }
                : {
                      onMenu: () => setNavOpen(true),
                      title: view === 'settings' ? 'Settings' : view === 'app' ? 'Apps' : 'Vizier',
                  }
        return (
            <div className="flex h-dvh min-w-0 flex-col bg-panel pb-safe text-fg" style={installed ? { height: '100lvh' } : undefined} onClick={onClick}>
                {!ownsTopBar && (
                    <MobileTopBar
                        {...bar}
                        onSearch={() => setSearchOpen(true)}
                        trailing={
                            <div className="flex items-center">
                                {onDetails && (
                                    <Button variant="ghost" size="sm" trailingIcon="chevron-down" onClick={() => setSwitcherOpen(true)}>
                                        Switch
                                    </Button>
                                )}
                                <NotificationsBell />
                            </div>
                        }
                    />
                )}
                <main className="flex min-h-0 min-w-0 flex-1 flex-col">
                    {!ownsTopBar && <ConnectionBanner className="pt-8" />}
                    {page}
                </main>
                <MobileNavDrawer />
                <AgentSwitcherSheet current={routeAgent ?? lastAgent} />
                <NotificationsPopup />
                <NotificationToasts />
                <Verifier />
                <ToastRegion />
                <NewAgent />
                <NameApp />
                <Omnisearch agentId={routeAgent} />
            </div>
        )
    }

    return (
        <div className="contents" onClick={onClick}>
            <ShellFrame
                rail={<ShellRail pathname={pathname} view={view} routeAgent={routeAgent} />}
                sidebar={sidebar}
                sidebarKey={sidebarKey}
                collapsed={view === 'agent' && sidebarCollapsed}
                // An app draws its own two panels.
                bare={view === 'app'}
                side={
                    inset.label !== undefined
                        ? {
                              label: inset.label,
                              width: sideWidth,
                              onWidthChange: setSideWidth,
                              content: <div ref={inset.setHost} className="flex min-h-0 flex-1 flex-col" />,
                          }
                        : undefined
                }
            >
                <SideInsetContext.Provider value={view === 'app' ? null : inset.slot}>
                    {/* Only an agent's column shuts; a phone never reaches this frame. */}
                    <SidebarToggleContext.Provider value={view === 'agent' ? sidebarToggle : null}>{page}</SidebarToggleContext.Provider>
                </SideInsetContext.Provider>
            </ShellFrame>
            <NotificationsPopup />
            <NotificationToasts />
            <Verifier />
            <ToastRegion />
            <NewAgent />
            <NameApp />
            <Omnisearch agentId={routeAgent} />
        </div>
    )
}

/**
 * The installed app on iOS draws the page over the whole screen, but once the keyboard has been
 * up `dvh` comes back short (812 of 874 on an iPhone 16 Pro) and stays there, lifting the composer.
 * `lvh` does not move, and in the installed app there is no browser toolbar for it to count. The
 * shell stays in the flow: a fixed one is cut at the shorter viewport and leaves a black band.
 */
function useInstalledIOS(): boolean {
    const [installed, setInstalled] = useState(false)
    useEffect(() => {
        setInstalled((navigator as Navigator & { standalone?: boolean }).standalone === true)
    }, [])
    return installed
}
