import type { ConnectionsTab, EssentialPage, MenuPage } from '@vizier/design'

export type AgentPage = EssentialPage | MenuPage | ConnectionsTab | 'chat'

/** Where each of an agent's pages lives, under `/:agentId`. */
export const PAGE_PATH: Record<AgentPage, string> = {
    chat: '/chat',
    memory: '/memory',
    artifacts: '/artifacts',
    tasks: '/tasks',
    triggers: '/triggers',
    skills: '/skills',
    functions: '/functions',
    learning: '/learning',
    connections: '/connections',
    channels: '/connections/channels',
    addons: '/connections/addons',
    mcp: '/connections/mcp',
    usage: '/usage',
    secrets: '/secrets',
    config: '/config',
    export: '/export',
}

/** Which of an agent's pages the path is on, if any: the most specific, so a Connections tab beats Connections. */
export function pageOf(pathname: string): AgentPage | undefined {
    const rest = '/' + pathname.split('/').slice(2).join('/')
    return (Object.entries(PAGE_PATH) as [AgentPage, string][])
        .filter(([, p]) => rest === p || rest.startsWith(p + '/'))
        .sort(([, a], [, b]) => b.length - a.length)[0]?.[0]
}

const TABS: readonly string[] = ['channels', 'addons', 'mcp']

/** The column's or the card menu's page a page sits under: a Connections tab is Connections. */
export function navPageOf(page: AgentPage | undefined): EssentialPage | MenuPage | 'chat' | undefined {
    return page && TABS.includes(page) ? 'connections' : (page as EssentialPage | MenuPage | 'chat' | undefined)
}

/**
 * The shell has four shapes: no column (Home and the New agent modal), the agent's column,
 * Settings', or an app, which draws its own two panels.
 */
export type ShellView = 'bare' | 'agent' | 'settings' | 'app'

export function viewOf(pathname: string, routeAgent: string | undefined): ShellView {
    if (pathname.startsWith('/apps/')) return 'app'
    if (pathname.startsWith('/settings')) return 'settings'
    return routeAgent ? 'agent' : 'bare'
}
