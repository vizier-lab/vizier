import { Button, Skeleton } from '@vizier/design'
import { useCallback, useEffect, useState } from 'react'
import { useNavigate, useParams } from 'react-router'
import {
    deleteGlobalServer,
    getPolicy,
    listGlobalServers,
    updateGlobalServer,
    type ConnectionPolicy,
    type GlobalServer,
} from '../api/endpoints/installIntegrations'
import { PERMISSIONS, useCan } from '../lib/access'
import { deleteServerQuestion, missingSecrets } from '../lib/installIntegrations'
import { ServerDialog } from '../screens/integrations/ServerForm'
import { GlobalSecretsProvider } from '../screens/secrets/SecretsProvider'
import { LoadFailed, NoAccess, Usage, useQuestion } from '../screens/settings/integrations/InstallPage'
import { PolicyForm } from '../screens/settings/integrations/PolicyForm'
import { Section } from '../screens/shared/Entries'
import { PageFrame } from '../screens/shared/PageFrame'
import { toast } from '../stores/toasts'

/** One global MCP server: which agents are connected to it, and where it is. */
export default function SettingsServer() {
    const { server: id = '' } = useParams()
    const allowed = useCan(PERMISSIONS.integrations)
    const navigate = useNavigate()
    const [data, setData] = useState<{ server: GlobalServer; policy: ConnectionPolicy }>()
    const [failed, setFailed] = useState(false)
    const [editing, setEditing] = useState(false)
    const [saves, setSaves] = useState(0)
    const { ask, dialog } = useQuestion()

    const load = useCallback(async () => {
        setFailed(false)
        try {
            const [servers, policy] = await Promise.all([listGlobalServers(), getPolicy({ kind: 'server', id })])
            const server = servers.find((s) => s.id === id)
            if (!server) return setFailed(true)
            setData({ server, policy })
            setSaves((n) => n + 1)
        } catch {
            setFailed(true)
        }
    }, [id])
    useEffect(() => {
        if (allowed) void load()
    }, [allowed, load])

    if (!allowed) return <NoAccess title="MCP servers" />
    const server = data?.server
    const remove = async (gone: GlobalServer) => {
        try {
            await deleteGlobalServer(gone.id, true)
            void navigate('/settings/mcp')
        } catch (e) {
            toast.error(`${gone.name} was not deleted`, e instanceof Error ? e.message : undefined)
        }
    }
    return (
        <PageFrame title={server?.name ?? 'MCP server'} width="column" back={{ href: '/settings/mcp', label: 'MCP servers' }}>
            {failed ? (
                <LoadFailed what="this server" onRetry={() => void load()} />
            ) : !server || !data ? (
                <Skeleton lines={6} />
            ) : (
                <PolicyForm
                    key={`${id}-${saves}`}
                    subject={{ kind: 'server', id }}
                    name={server.name}
                    on={server.enabled}
                    policy={data.policy}
                    requiredNote="If the server is down, agents work on without its tools."
                    onSaved={async () => {
                        await load()
                        toast.success(`${server.name} saved`)
                    }}
                >
                    <Section title="Connection" description={missingSecrets(server) ?? (server.description || 'Owners never see its address or a key.')}>
                        <Button size="sm" className="self-start" onClick={() => setEditing(true)}>
                            Edit connection
                        </Button>
                    </Section>
                    <Section title="In use">
                        <span className="type-ui">
                            <Usage agents={server.agents} on={server.enabled} what={server.name} page="mcp" />
                        </span>
                    </Section>
                </PolicyForm>
            )}
            <GlobalSecretsProvider>
                <ServerDialog
                    editing={editing && server ? server : null}
                    shared={{ agents: server?.agents.length ?? 0 }}
                    failure={server ? missingSecrets(server) : undefined}
                    onClose={() => setEditing(false)}
                    onRemove={() => server && ask(deleteServerQuestion(server), () => void remove(server), true)}
                    onSave={async (values) => {
                        await updateGlobalServer(id, values)
                        await load()
                        setEditing(false)
                    }}
                />
            </GlobalSecretsProvider>
            {dialog}
        </PageFrame>
    )
}
