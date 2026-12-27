import { NavItem, NavSection, SettingsNav, type SettingsPage } from '@vizier/design'
import { transport } from '../../api/transport'
import { useSession } from '../../stores/session'

/** The Settings rail, plus Sharing and Desktop groups when applicable. */
export function SettingsSidebar({ active, admin }: { active: string; admin: boolean }) {
    // The app's own settings and its accounts, in either mode.
    const desktop = transport.authMode !== 'http'
    const can = useSession((s) => s.can)
    const canShare = can('agents:share_conversations')
    const nav = <SettingsNav active={active as SettingsPage} hrefFor={(p) => `/settings/${p}`} showAdministration={admin} showIntegrations={can('settings:integrations')} showGlobalSecrets={can('settings:secrets')} showCleanup={can('settings:cleanup')} showPlugins={can('settings:plugins')} />
    return (
        <div className="flex h-full w-256 shrink-0 flex-col bg-shell">
            <div className="shrink-0 [&>nav]:h-auto">{nav}</div>
            {canShare && (
                <nav aria-label="Sharing settings" className="pr-12 pb-8">
                    <NavSection label="Sharing">
                        <NavItem icon="link" label="Shared conversations" href="/settings/shares" active={active === 'shares'} />
                    </NavSection>
                </nav>
            )}
            {desktop && (
                <nav aria-label="Desktop settings" className="pr-12 pb-12">
                    <NavSection label="Desktop">
                        <NavItem icon="settings" label="Desktop" href="/settings/desktop" active={active === 'desktop'} />
                        <NavItem icon="companion" label="Agent access" href="/settings/agent-access" active={active === 'agent-access'} />
                    </NavSection>
                </nav>
            )}
        </div>
    )
}
