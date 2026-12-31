import type { IconName } from '@vizier/design'
import type { Agent } from '../../api/endpoints/agents'
import { canManageIntegrations, hiddenAgentPages } from '../../lib/access'
import { PAGE_PATH, type AgentPage } from '../shell/pages'
import { matchesAll } from './match'

export type PageHit = {
    href: string
    title: string
    /** "Settings", or the agent's name, with "Connections" for one of its tabs. */
    place: string
    icon: IconName
    keywords: string
    agentId?: string
}

type Who = { can: (permission: string) => boolean; desktop: boolean }

type SettingsEntry = { path: string; title: string; icon: IconName; keywords: string; allowed?: (who: Who) => boolean }

const admin = ({ can }: Who) => can('settings:providers') || can('users:manage') || can('roles:manage')
const installConnections = ({ can }: Who) => can('settings:integrations')

export const SETTINGS_PAGES: SettingsEntry[] = [
    { path: '/settings/profile', title: 'Profile', icon: 'user', keywords: 'account username name password sign in' },
    { path: '/settings/appearance', title: 'Appearance', icon: 'theme', keywords: 'theme dark light colors font background picture wallpaper' },
    { path: '/settings/shortcuts', title: 'Shortcuts', icon: 'keyboard', keywords: 'keyboard keys hotkeys keybindings' },
    { path: '/settings/api-keys', title: 'API keys', icon: 'key', keywords: 'api key token access' },
    { path: '/settings/agent-changes', title: 'Agent changes', icon: 'history', keywords: 'history log audit' },
    { path: '/settings/shares', title: 'Shared conversations', icon: 'link', keywords: 'share link public', allowed: ({ can }) => can('agents:share_conversations') },
    { path: '/settings/providers', title: 'Providers', icon: 'cloud', keywords: 'model models api key llm', allowed: admin },
    { path: '/settings/users', title: 'Users', icon: 'users', keywords: 'people accounts invite', allowed: admin },
    { path: '/settings/roles', title: 'Roles', icon: 'shield', keywords: 'permissions access', allowed: admin },
    { path: '/settings/plugins', title: 'Plugins', icon: 'package', keywords: 'install extensions tools hooks widgets', allowed: ({ can }) => can('settings:plugins') },
    { path: '/settings/cleanup', title: 'Cleanup', icon: 'broom', keywords: 'delete old conversations storage disk', allowed: ({ can }) => can('settings:cleanup') },
    { path: '/settings/channels', title: 'Channels', icon: 'chat', keywords: 'discord telegram whatsapp bot connections', allowed: installConnections },
    { path: '/settings/addons', title: 'Addons', icon: 'addons', keywords: 'connections tools', allowed: installConnections },
    { path: '/settings/mcp', title: 'MCP servers', icon: 'mcp', keywords: 'connections tools model context protocol', allowed: installConnections },
    { path: '/settings/secrets', title: 'Global secrets', icon: 'key', keywords: 'connections api key token password credentials', allowed: ({ can }) => can('settings:secrets') },
    { path: '/settings/desktop', title: 'Desktop', icon: 'settings', keywords: 'app startup tray updates', allowed: ({ desktop }) => desktop },
    {
        path: '/settings/agent-access',
        title: 'Agent access',
        icon: 'companion',
        keywords: 'web browser companion screen mouse keyboard sign-ins signins forget',
        allowed: ({ desktop }) => desktop,
    },
]

type AgentEntry = { page: AgentPage; title: string; icon: IconName; keywords: string; tab?: boolean }

export const AGENT_PAGES: AgentEntry[] = [
    { page: 'memory', title: 'Memory', icon: 'memory', keywords: 'documents notes bundles' },
    { page: 'artifacts', title: 'Artifacts', icon: 'file', keywords: 'files uploads downloads' },
    { page: 'tasks', title: 'Schedule', icon: 'calendar', keywords: 'tasks cron reminders' },
    { page: 'triggers', title: 'Triggers', icon: 'radio', keywords: 'webhooks events' },
    { page: 'skills', title: 'Skills', icon: 'skills', keywords: 'commands' },
    { page: 'functions', title: 'Functions', icon: 'functions', keywords: 'tools scripts' },
    { page: 'learning', title: 'Learning', icon: 'notebook-pen', keywords: 'reflection dreaming journal' },
    { page: 'connections', title: 'Connections', icon: 'connections', keywords: 'bots' },
    { page: 'channels', title: 'Channels', icon: 'chat', keywords: 'discord telegram whatsapp', tab: true },
    { page: 'addons', title: 'Addons', icon: 'addons', keywords: 'tools search browser', tab: true },
    { page: 'mcp', title: 'MCP servers', icon: 'mcp', keywords: 'tools model context protocol', tab: true },
    { page: 'usage', title: 'Usage', icon: 'usage', keywords: 'tokens cost spend' },
    { page: 'secrets', title: 'Secrets', icon: 'lock', keywords: 'api key token password environment' },
    { page: 'config', title: 'Config', icon: 'settings', keywords: 'model prompt settings share delete' },
    { page: 'export', title: 'Export', icon: 'download', keywords: 'save file copy move backup vz vizierfile' },
]

/** Connections' tabs with nothing on them for someone who may only read its chats. */
const MANAGED_TABS = new Set<string>(['addons', 'mcp'])

/**
 * Every Settings page the person's role shows, and every page of `agents` their access covers,
 * that the words name by title, place or keyword.
 */
export function pageHits(words: string[], who: Who, agents: Agent[]): PageHit[] {
    const settings = SETTINGS_PAGES.filter((p) => p.allowed?.(who) ?? true).map(
        (p): PageHit => ({ href: p.path, title: p.title, place: 'Settings', icon: p.icon, keywords: p.keywords })
    )
    const own = agents.flatMap((agent) => {
        const hidden: string[] = hiddenAgentPages(agent)
        return AGENT_PAGES.filter((p) => !hidden.includes(p.tab ? 'connections' : p.page) && (!MANAGED_TABS.has(p.page) || canManageIntegrations(agent))).map(
            (p): PageHit => ({
                href: `/${agent.agent_id}${PAGE_PATH[p.page]}`,
                title: p.title,
                place: p.tab ? `${agent.name} › Connections` : agent.name,
                icon: p.icon,
                keywords: p.keywords,
                agentId: agent.agent_id,
            })
        )
    })
    const hits = [...settings, ...own].filter((p) => matchesAll(words, p.title, p.place, p.keywords))
    // A page named by its title comes before one found by a keyword.
    return hits.sort((a, b) => Number(!matchesAll(words, a.title)) - Number(!matchesAll(words, b.title)))
}
