import { useSession } from '../stores/session'

export const PERMISSIONS = {
    providers: 'settings:providers',
    users: 'users:manage',
    roles: 'roles:manage',
    createAgent: 'all_agents:create',
    shellConfig: 'agents:shell_config',
} as const

/** Whether the current person may manage integrations on `agent`. */
export function canManageIntegrations(agent: { owner_id?: string }): boolean {
    const { user, can } = useSession.getState()
    if (!user) return false
    return (
        can('all_agents:integrations:manage') ||
        (can('owned_agents:integrations:manage') && agent.owner_id === user.user_id)
    )
}

/** Whether the current person may manage the secrets of `agent`. Mirrors the server rule. */
export function canManageSecrets(agent: { owner_id?: string }): boolean {
    const { user, can } = useSession.getState()
    if (!user) return false
    return (
        can('all_agents:secret') ||
        (can('owned_agents:secret') && agent.owner_id === user.user_id)
    )
}

/** Whether the current person may edit, switch off, roll back or delete `agent`'s functions and
 * rename their categories. Mirrors `custom_tools/access.rs`; seeing them needs only the agent. */
export function canManageFunctions(agent: { owner_id?: string }): boolean {
    const { user, can } = useSession.getState()
    if (!user) return false
    return (
        can('all_agents:manage_functions') ||
        (can('owned_agents:manage_functions') && agent.owner_id === user.user_id)
    )
}

/** Whether the current person may see `agent`'s artifact gallery and content. Mirrors
 * `src/artifacts/access.rs`: manage implies view, owned requires ownership. */
export function canViewArtifacts(agent: { owner_id?: string }): boolean {
    const { user, can } = useSession.getState()
    if (!user) return false
    return (
        can('all_agents:view_artifacts') ||
        can('all_agents:manage_artifacts') ||
        ((can('owned_agents:view_artifacts') || can('owned_agents:manage_artifacts')) &&
            agent.owner_id === user.user_id)
    )
}

/** Whether the current person may promote or delete `agent`'s artifacts. */
export function canManageArtifacts(agent: { owner_id?: string }): boolean {
    const { user, can } = useSession.getState()
    if (!user) return false
    return (
        can('all_agents:manage_artifacts') ||
        (can('owned_agents:manage_artifacts') && agent.owner_id === user.user_id)
    )
}

/** Whether the current person may see `agent`'s triggers, events and runs. Mirrors
 * `crates/vizier-core/src/triggers/access.rs`: manage implies view, and seeing the agent grants
 * nothing. */
export function canViewTriggers(agent: { owner_id?: string }): boolean {
    const { user, can } = useSession.getState()
    if (!user) return false
    return (
        can('all_agents:view_triggers') ||
        (can('owned_agents:view_triggers') && agent.owner_id === user.user_id) ||
        canManageTriggers(agent)
    )
}

/** Whether the current person may create, change, test, approve and delete `agent`'s triggers. */
export function canManageTriggers(agent: { owner_id?: string }): boolean {
    const { user, can } = useSession.getState()
    if (!user) return false
    return (
        can('all_agents:manage_triggers') ||
        (can('owned_agents:manage_triggers') && agent.owner_id === user.user_id)
    )
}

/** Whether the current person may create, switch on or approve a webhook, or replace its secret. */
export function canPublishWebhooks(agent: { owner_id?: string }): boolean {
    const { user, can } = useSession.getState()
    if (!user) return false
    return (
        canManageTriggers(agent) &&
        (can('all_agents:public_webhooks') || (can('owned_agents:public_webhooks') && agent.owner_id === user.user_id))
    )
}

export function canViewUsage(): boolean {
    return useSession.getState().user != null
}

export function useCan(permission: string): boolean {
    return useSession((s) => s.user?.permissions.includes(permission) ?? false)
}

/** Whether the current person may share conversations of `agent`: the owned or the all-agents
 * permission (`owned_agents:` needs ownership). Hides the Share button; the server decides. */
export function canShareConversations(agent: { owner_id?: string } | undefined): boolean {
    const { user, can } = useSession.getState()
    if (!user || !agent) return false
    return can('all_agents:share_conversations') || (can('owned_agents:share_conversations') && agent.owner_id === user.user_id)
}
