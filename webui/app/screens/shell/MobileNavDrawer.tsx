import { AccountsMenuSection, NavItem, SlideOver, UserMenu } from '@vizier/design'
import { useLocation, useNavigate } from 'react-router'
import { transport } from '../../api/transport'
import { hasBothVariants, useAppearance } from '../../stores/appearance'
import { useAgents } from '../../stores/agents'
import { useNav } from '../../stores/nav'
import { AppSidebarPane, useSidebarView } from '../apps/AppSidebarPane'
import { useNotifications } from '../../stores/notifications'
import { useSession } from '../../stores/session'
import { activeAccount, useAccounts } from '../../stores/accounts'
import { useMenuAccounts } from '../accounts/menuAccounts'
import { menuPerson } from './menuPerson'

/**
 * The phone's menu: the app, not the agent. Home, Chat, Settings and Theme, and the
 * person at the foot. Everything about one agent is on its details page, reached from the top bar.
 */
export function MobileNavDrawer() {
    const navigate = useNavigate()
    const { pathname } = useLocation()
    const open = useNav((s) => s.open)
    const setOpen = useNav((s) => s.setOpen)
    const lastAgent = useNav((s) => s.lastAgent)
    const agents = useAgents((s) => s.agents)
    const { user, signOut } = useSession()
    const resetNotifications = useNotifications((s) => s.reset)
    const canSwitch = useAppearance((s) => hasBothVariants(s.paint))
    const toggleMode = useAppearance((s) => s.toggleMode)
    const menu = useMenuAccounts()
    const active = useAccounts((s) => activeAccount(s))

    // Chat goes back to the agent the person was last on, else the first one there is.
    const chatAgent = lastAgent && agents.some((a) => a.agent_id === lastAgent) ? lastAgent : agents[0]?.agent_id
    const appId = pathname.startsWith('/apps/') ? pathname.split('/')[2] : undefined
    const sidebar = useSidebarView(appId)
    const inChat = /^\/[^/]+\/chat(\/|$)/.test(pathname)

    return (
        <SlideOver open={open} side="left" title="Vizier" onClose={() => setOpen(false)} className="w-304!">
            {appId && sidebar.description && (
                <>
                    <AppSidebarPane appId={appId} onUsed={() => setOpen(false)} className="h-auto! min-h-0 shrink" />
                    <div className="h-px shrink-0 bg-border" />
                </>
            )}
            <nav aria-label="Main" className="flex flex-col gap-2">
                <NavItem icon="home" label="Home" href="/" active={pathname === '/'} />
                {chatAgent && <NavItem icon="chat" label="Chat" href={`/${chatAgent}/chat`} active={inChat} />}
            </nav>
            <div className="h-px shrink-0 bg-border" />
            <div className="flex flex-col gap-2">
                <NavItem
                    icon="smile"
                    label="Change your avatar"
                    onSelect={() => {
                        setOpen(false)
                        navigate('/settings/profile?avatar')
                    }}
                />
                <NavItem icon="settings" label="Settings" href="/settings/profile" active={pathname.startsWith('/settings')} />
                {canSwitch && <NavItem icon="theme" label="Theme" onSelect={toggleMode} />}
            </div>
            <div className="flex-1" />
            {menu && (
                <div role="menu" aria-label="Accounts" className="flex flex-col">
                    <AccountsMenuSection accounts={menu} roomy onDone={() => setOpen(false)} />
                </div>
            )}
            {/* The desktop owner is signed in by opening the app: the design's Sign out is hidden. */}
            <div className={transport.authMode === 'desktop' ? 'contents [&_button[aria-label="Sign out"]]:hidden' : 'contents'}>
                <UserMenu
                    {...menuPerson(user)}
                    className="-mx-20 -mb-20 px-10"
                    onOpenProfile={() => navigate('/settings/profile')}
                    accounts={menu ?? undefined}
                    signOutLabel={active?.kind === 'server' ? `Sign out of ${active.label}` : undefined}
                    onSignOut={() => {
                        setOpen(false)
                        signOut()
                        resetNotifications()
                        if (transport.authMode === 'http') navigate('/login')
                    }}
                />
            </div>
        </SlideOver>
    )
}
