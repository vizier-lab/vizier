import type { EssentialPage, MenuPage } from '@vizier/design'

export type AgentPage = EssentialPage | MenuPage | 'chat'

/** Where each of an agent's pages lives, under `/:agentId`. */
export const PAGE_PATH: Record<AgentPage, string> = {
    chat: '/chat',
    memory: '/memory',
    artifacts: '/artifacts',
    tasks: '/tasks',
    triggers: '/triggers',
    skills: '/skills',
    functions: '/functions',
    dreams: '/dream',
    channels: '/integrations/channels',
    addons: '/integrations/addons',
    mcp: '/integrations/mcp',
    usage: '/usage',
    secrets: '/secrets',
    config: '/config',
}

/** Which of an agent's pages the path is on, if any. */
export function pageOf(pathname: string): AgentPage | undefined {
    const rest = '/' + pathname.split('/').slice(2).join('/')
    // A project session is a chat screen reached through the project route.
    if (rest.startsWith('/projects/')) return 'chat'
    return (Object.entries(PAGE_PATH) as [AgentPage, string][]).find(([, p]) => rest === p || rest.startsWith(p + '/'))?.[0]
}

/**
 * The shell has four shapes: no column (Home and the New agent modal), the agent's column,
 * Settings', or an app, which draws its own two panels (spec 072).
 */
export type ShellView = 'bare' | 'agent' | 'settings' | 'app'

export function viewOf(pathname: string, routeAgent: string | undefined): ShellView {
    if (pathname.startsWith('/apps/')) return 'app'
    if (pathname.startsWith('/settings')) return 'settings'
    return routeAgent ? 'agent' : 'bare'
}
