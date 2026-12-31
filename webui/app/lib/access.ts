import type { AgentDetailsPage, EssentialPage, MenuPage } from '@vizier/design'
import { useAgents } from '../stores/agents'
import { useSession } from '../stores/session'
import { APP_FEATURE_KINDS } from './integrations'

/** Install-wide role permissions the WebUI asks about. Per-agent rights come from `agent.access`. */
export const PERMISSIONS = {
    providers: 'settings:providers',
    integrations: 'settings:integrations',
    globalSecrets: 'settings:secrets',
    plugins: 'settings:plugins',
    users: 'users:manage',
    roles: 'roles:manage',
    createAgent: 'agents:create',
} as const

/** One thing a person may do on an agent, as the server names it (`AgentAction`). */
export type AgentAction =
    | 'chat'
    | 'read_memory'
    | 'write_memory'
    | 'read_artifacts'
    | 'manage_artifacts'
    | 'read_tasks'
    | 'manage_tasks'
    | 'open_public_webhook'
    | 'read_platform_chats'
    | 'share_conversation'
    | 'override_model'
    | 'view_config'
    | 'edit_config'
    | 'delete'
    | 'manage_sharing'
    | 'secrets'
    | 'integrations'
    | 'functions'
    | 'shell'

/** `owner`, `admin`, `viewer`, a share preset (`chat`, `collaborator`, `full`) or `custom`. */
export type AccessLevel = 'owner' | 'admin' | 'viewer' | 'chat' | 'collaborator' | 'full' | 'custom'

/** The caller's access to one agent, computed by the server on every agent response. */
export type AgentAccess = { level: AccessLevel; actions: AgentAction[] }

type WithAccess = { access?: AgentAccess | null } | undefined | null

/** Whether the server allows `action` on `agent` for the current person. Hiding is UX only: the
 * server refuses a direct request either way. An agent read without `access` allows nothing. */
export function allows(agent: WithAccess, action: AgentAction): boolean {
    return !!agent?.access?.actions.includes(action)
}

export const canManageIntegrations = (agent: WithAccess) => allows(agent, 'integrations')
export const canManageSecrets = (agent: WithAccess) => allows(agent, 'secrets')
export const canManageFunctions = (agent: WithAccess) => allows(agent, 'functions')
export const canViewArtifacts = (agent: WithAccess) => allows(agent, 'read_artifacts')
export const canManageArtifacts = (agent: WithAccess) => allows(agent, 'manage_artifacts')
export const canViewTriggers = (agent: WithAccess) => allows(agent, 'read_tasks')
export const canManageTriggers = (agent: WithAccess) => allows(agent, 'manage_tasks')
export const canPublishWebhooks = (agent: WithAccess) => allows(agent, 'manage_tasks') && allows(agent, 'open_public_webhook')
export const canShareConversations = (agent: WithAccess) => allows(agent, 'share_conversation')
export const canEditAgent = (agent: WithAccess) => allows(agent, 'edit_config')
export const canReadMemory = (agent: WithAccess) => allows(agent, 'read_memory')
export const canWriteMemory = (agent: WithAccess) => allows(agent, 'write_memory')
export const canReadTasks = (agent: WithAccess) => allows(agent, 'read_tasks')
export const canManageTasks = (agent: WithAccess) => allows(agent, 'manage_tasks')

/** Connections is also where chats from other channels and consultations are read, by who may not manage them. */
const canOpenConnections = (agent: WithAccess) => canManageIntegrations(agent) || allows(agent, 'read_platform_chats') || canEditAgent(agent)

/** The agent's column pages the person's access doesn't cover. */
export function hiddenEssentialPages(agent: WithAccess): EssentialPage[] {
    const hidden: EssentialPage[] = []
    if (!canViewArtifacts(agent)) hidden.push('artifacts')
    if (!canReadTasks(agent)) hidden.push('tasks', 'triggers')
    if (!canOpenConnections(agent)) hidden.push('connections')
    return hidden
}

/** The agent menu's pages the person's access doesn't cover. */
export function hiddenMenuPages(agent: WithAccess): MenuPage[] {
    const hidden: MenuPage[] = []
    if (!canReadMemory(agent)) hidden.push('memory', 'skills')
    if (!canManageFunctions(agent)) hidden.push('functions')
    // What it learned quotes its chats: the server gives it to those who may edit the agent.
    if (!canEditAgent(agent)) hidden.push('learning', 'config', 'export')
    if (!canManageSecrets(agent)) hidden.push('secrets')
    return hidden
}

/** Every agent page the person's access doesn't cover, for the phone's details list. */
export function hiddenAgentPages(agent: WithAccess): AgentDetailsPage[] {
    return [...hiddenEssentialPages(agent), ...hiddenMenuPages(agent)]
}

/** How a person reached the agent, for the badge beside its name; owners get none. */
export const LEVEL_LABEL: Record<AccessLevel, string | null> = {
    owner: null,
    admin: 'Admin',
    viewer: 'Viewer',
    chat: 'Chat',
    collaborator: 'Collaborator',
    full: 'Full',
    custom: 'Custom',
}

/** What each level lets the person do, in one sentence, for the badge's popover. */
export const LEVEL_DESCRIPTION: Record<AccessLevel, string> = {
    owner: 'You own this agent.',
    admin: 'Your role lets you manage every agent as its owner.',
    viewer: 'Your role lets you see every agent: chat, and read its memory, files and tasks.',
    chat: 'You can chat with this agent. Nothing else.',
    collaborator: 'You can chat and read its memory, files and tasks.',
    full: 'You can chat, change its memory, files and tasks, read its Discord, Telegram and WhatsApp chats, share conversations and choose a model.',
    custom: 'The owner chose what you can do here.',
}

/** Whether the current person may do `action` on the agent with this id, as a hook. */
export function useAgentAllows(agentId: string | undefined, action: AgentAction): boolean {
    return useAgents((s) => allows(s.agents.find((a) => a.agent_id === agentId), action))
}

/** An addon as far as its permission goes. */
type Guarded = { id: string; required_permission?: string | null; turned_off?: boolean }

/** Whether a person holding these permissions may add this addon, or turn it back on. Nobody may while it is off for the install. */
export function mayAddAddon(kind: Guarded | undefined, permissions: string[]): boolean {
    if (kind?.turned_off) return false
    return !kind?.required_permission || permissions.includes(kind.required_permission)
}

/** The addons to offer: not on the agent yet, and the person may add them. */
export function offeredAddons<K extends Guarded>(kinds: K[], installed: string[], permissions: string[]): K[] {
    return kinds.filter((k) => !APP_FEATURE_KINDS.has(k.id) && !installed.includes(k.id) && mayAddAddon(k, permissions))
}

export function canViewUsage(): boolean {
    return useSession.getState().user != null
}

const NONE: string[] = []

/** The current person's permissions, as a hook. */
export function usePermissions(): string[] {
    return useSession((s) => s.user?.permissions ?? NONE)
}

export function useCan(permission: string): boolean {
    return useSession((s) => s.user?.permissions.includes(permission) ?? false)
}

/** Adding addons or letting an agent change its own connections needs this, even on one's own agent. */
export const INTEGRATIONS_PERMISSION = 'agents:integrations'

/**
 * Whether a new agent may be given this addon by this person: managing an agent's addons needs
 * `agents:integrations` on top of whatever the addon itself asks for (Shell, Metavizier). Hiding is
 * only for the person's sake: the server refuses either way.
 */
export function mayOfferAddon(kind: Guarded | undefined, permissions: string[]): boolean {
    return !APP_FEATURE_KINDS.has(kind?.id ?? '') && permissions.includes(INTEGRATIONS_PERMISSION) && mayAddAddon(kind, permissions)
}

/** Whether this person may let a new agent change its own connections. */
export const maySelfManage = (permissions: string[]) => permissions.includes(INTEGRATIONS_PERMISSION)
