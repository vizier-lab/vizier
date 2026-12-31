import { Button, EmptyState, EntryList, EntryRow, Skeleton } from '@vizier/design'
import { useCallback, useEffect, useState } from 'react'
import {
    createGlobalServer,
    getPolicy,
    listGlobalServers,
    setPolicy,
    updateGlobalServer,
    type GlobalServer,
} from '../api/endpoints/installIntegrations'
import { PERMISSIONS, useCan } from '../lib/access'
import { liftQuestion, missingSecrets, turnOffQuestion } from '../lib/installIntegrations'
import { withAvailability, type Availability } from '../lib/policy'
import { ServerDialog } from '../screens/integrations/ServerForm'
import { GlobalSecretsProvider } from '../screens/secrets/SecretsProvider'
import { LoadFailed, NoAccess, UsagePick, UsageSwitch, useQuestion } from '../screens/settings/integrations/InstallPage'
import { questionFor, useInstallKinds } from '../screens/settings/integrations/useInstallKinds'
import { Section, Sections, useGo } from '../screens/shared/Entries'
import { PageFrame } from '../screens/shared/PageFrame'
import { toast } from '../stores/toasts'

/** Whether agents may have MCP servers of their own, and the ones set up for all of them. */
export default function SettingsMcp() {
    const allowed = useCan(PERMISSIONS.integrations)
    const { kinds, failed: kindsFailed, reload: reloadKinds, save, isSaving } = useInstallKinds(allowed)
    const [servers, setServers] = useState<GlobalServer[]>()
    const [serversFailed, setServersFailed] = useState(false)
    const [editing, setEditing] = useState<'new' | null>(null)
    const [busy, setBusy] = useState<string>()
    const { ask, dialog } = useQuestion()
    const go = useGo()

    const load = useCallback(async () => {
        setServersFailed(false)
        try {
            setServers(await listGlobalServers())
        } catch {
            setServersFailed(true)
        }
    }, [])
    useEffect(() => {
        if (allowed) void load()
    }, [allowed, load])
    if (!allowed) return <NoAccess title="MCP servers" />

    /** Off, or which way agents have it. */
    const give = async (server: GlobalServer, availability: Availability) => {
        setBusy(server.id)
        const subject = { kind: 'server' as const, id: server.id }
        try {
            if (availability !== 'off' && !server.enabled) await updateGlobalServer(server.id, { enabled: true })
            if (availability !== 'off' || server.availability !== 'available') {
                await setPolicy(subject, withAvailability(await getPolicy(subject), availability === 'off' ? 'available' : availability))
            }
            if (availability === 'off') await updateGlobalServer(server.id, { enabled: false })
        } catch (e) {
            toast.error(`${server.name} was not changed`, e instanceof Error ? e.message : undefined)
        } finally {
            await load()
            setBusy(undefined)
        }
    }

    const own = kinds?.find((k) => k.id === 'mcp')
    const failed = kindsFailed || serversFailed
    const ready = !!own && !!servers && !failed
    const add = (
        <Button variant="primary" icon="plus" onClick={() => setEditing('new')}>
            Add server
        </Button>
    )

    return (
        <PageFrame title="MCP servers" width="column" actions={ready && servers.length > 0 ? add : undefined}>
            {failed ? (
                <LoadFailed
                    what="MCP servers"
                    onRetry={() => {
                        void reloadKinds()
                        void load()
                    }}
                />
            ) : !ready ? (
                <Skeleton variant="sections" />
            ) : (
                <Sections>
                    <Section title="Global servers" description="Set up once here, then connected from an agent’s MCP page.">
                        {servers.length === 0 ? (
                            <EmptyState
                                icon="mcp"
                                title="No global servers yet"
                                message="Set up a server once, such as GitHub or your own tools, and connect it to as many agents as you like."
                                action={add}
                            />
                        ) : (
                            <EntryList aria-label="Global servers">
                                {servers.map((server) => (
                                    <EntryRow
                                        key={server.id}
                                        mono
                                        name={server.name}
                                        detail={missingSecrets(server) ?? (server.description || undefined)}
                                        fact={server.enabled && server.missing_secrets.length > 0 ? 'Not working' : undefined}
                                        tone={server.enabled && server.missing_secrets.length > 0 ? 'failed' : undefined}
                                        off={!server.enabled}
                                        {...go(`/settings/mcp/${encodeURIComponent(server.id)}`)}
                                        action={
                                            <UsagePick
                                                agents={server.agents}
                                                value={server.enabled ? server.availability : 'off'}
                                                what={server.name}
                                                page="mcp"
                                                busy={busy === server.id}
                                                onChange={(value) =>
                                                    ask(
                                                        value !== 'off' ? null : server.availability === 'required' ? liftQuestion(server) : turnOffQuestion({ ...server, family: 'mcp' }),
                                                        () => void give(server, value)
                                                    )
                                                }
                                            />
                                        }
                                    />
                                ))}
                            </EntryList>
                        )}
                    </Section>
                    <Section
                        title="Agents’ own servers"
                        description={own.on ? 'Anyone who manages an agent can add them, including local ones, which run commands on the machine running Vizier.' : 'Agents can only use the global servers.'}
                    >
                        <EntryList aria-label="Agents’ own servers">
                            <EntryRow
                                name="Agents can have their own servers"
                                off={!own.on}
                                action={
                                    <UsageSwitch
                                        agents={own.agents}
                                        on={own.on}
                                        what="their own servers"
                                        page="mcp"
                                        label="Agents can have their own servers"
                                        busy={isSaving(own.id)}
                                        onChange={(on) => ask(questionFor(own, on), () => void save(own, on))}
                                    />
                                }
                            />
                        </EntryList>
                    </Section>
                </Sections>
            )}
            <GlobalSecretsProvider>
                <ServerDialog
                    editing={editing}
                    shared={{ agents: 0 }}
                    onClose={() => setEditing(null)}
                    onSave={async (values) => {
                        await createGlobalServer(values)
                        await load()
                        setEditing(null)
                    }}
                />
            </GlobalSecretsProvider>
            {dialog}
        </PageFrame>
    )
}
