import { createContext, useCallback, useContext, useEffect, useMemo, useState, type ReactNode } from 'react'
import { agentSecrets, globalSecrets, type SecretStore } from '../../api/endpoints/secrets'
import { PERMISSIONS, canManageSecrets, useCan } from '../../lib/access'
import { holdsRef, type SecretScope } from '../../lib/secretRefs'
import { useAgents } from '../../stores/agents'

/** The secrets a connection's fields may refer to. */
export type SecretSource = {
    scope: SecretScope
    /** "one of Archivist’s secrets", "a global secret". */
    whose: string
    store: SecretStore
    /** Whether this person may use them. If not, a connection that does can't be changed by them. */
    canUse: boolean
    /** Their names, once loaded, for someone who may use them. */
    names?: string[]
    reload: () => Promise<void>
}

const Source = createContext<SecretSource | null>(null)

/** `null` where there are no secrets to refer to: an agent that isn't created yet. */
export const useSecretSource = () => useContext(Source)

function Provider({ scope, whose, store, canUse, children }: Omit<SecretSource, 'names' | 'reload'> & { children: ReactNode }) {
    const [names, setNames] = useState<string[]>()
    const reload = useCallback(async () => {
        if (!canUse) return
        try {
            setNames((await store.list()).items.map((s) => s.name))
        } catch {
            // The menu then offers only to add one, which says what is wrong.
            setNames((known) => known ?? [])
        }
    }, [store, canUse])
    useEffect(() => {
        setNames(undefined)
        void reload()
    }, [reload])
    const source = useMemo(() => ({ scope, whose, store, canUse, names, reload }), [scope, whose, store, canUse, names, reload])
    return <Source.Provider value={source}>{children}</Source.Provider>
}

/** Around an agent's connections: their fields may use the agent's own secrets. */
export function AgentSecretsProvider({ agentId, children }: { agentId: string; children: ReactNode }) {
    const agent = useAgents((s) => s.agents.find((a) => a.agent_id === agentId))
    const store = useMemo(() => agentSecrets(agentId), [agentId])
    return (
        <Provider scope="agent" whose={`one of ${agent?.name ?? agentId}’s secrets`} store={store} canUse={canManageSecrets(agent)}>
            {children}
        </Provider>
    )
}

/** Around the global servers: their fields may use the global secrets. */
export function GlobalSecretsProvider({ children }: { children: ReactNode }) {
    return (
        <Provider scope="global" whose="a global secret" store={globalSecrets} canUse={useCan(PERMISSIONS.globalSecrets)}>
            {children}
        </Provider>
    )
}

/**
 * Why `what` can't be changed by this person, if one of these texts refers to a secret they may not
 * manage: whoever decides where a secret is sent can read it. The server refuses either way.
 */
export function lockReason(source: SecretSource | null, what: string, texts: unknown[]): string | undefined {
    if (!source || source.canUse || !texts.some(holdsRef)) return undefined
    return `Locked because ${what} uses ${source.whose}, which your role can’t manage.`
}
