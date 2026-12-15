import { Button, EmptyState, Icon, InstallSwitchRow, PanelHeader, Skeleton } from '@vizier/design'
import { useCallback, useEffect, useRef, useState, type ReactNode } from 'react'
import {
    createGlobalServer,
    deleteGlobalServer,
    listGlobalServers,
    updateGlobalServer,
    type GlobalServer,
} from '../api/endpoints/installIntegrations'
import { PERMISSIONS, useCan } from '../lib/access'
import { deleteServerQuestion, turnOffQuestion } from '../lib/installIntegrations'
import { ServerForm } from '../screens/integrations/ServerForm'
import { LoadFailed, NoAccess, Usage, useQuestion } from '../screens/settings/integrations/InstallPage'
import { questionFor, useInstallKinds } from '../screens/settings/integrations/useInstallKinds'
import { PageFrame } from '../screens/shared/PageFrame'
import { Panes } from '../screens/shared/Panes'
import { toast } from '../stores/toasts'

/** Whether agents may have MCP servers of their own, and the ones set up for all of them. */
export default function SettingsMcp() {
    const allowed = useCan(PERMISSIONS.integrations)
    const { kinds, failed: kindsFailed, reload: reloadKinds, save, isSaving } = useInstallKinds(allowed)
    const [servers, setServers] = useState<GlobalServer[]>()
    const [serversFailed, setServersFailed] = useState(false)
    const [editing, setEditing] = useState<GlobalServer | 'new' | null>(null)
    const [busy, setBusy] = useState<string>()
    const { ask, dialog } = useQuestion()
    // The form's opener, so closing it returns the focus there.
    const opener = useRef<string | null>(null)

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

    const edit = (what: GlobalServer | 'new') => {
        opener.current = what === 'new' ? 'new' : what.id
        setEditing(what)
    }
    const close = () => {
        setEditing(null)
        const focus = () => document.querySelector<HTMLElement>(`[data-opens="${opener.current}"]`)?.focus()
        // A question still closing gives the focus to what asked it, which may be gone by now.
        const question = document.querySelector('dialog[open]')
        if (question) question.addEventListener('close', () => requestAnimationFrame(focus), { once: true })
        else requestAnimationFrame(focus)
    }
    const put = (server: GlobalServer) => setServers((all) => all?.map((s) => (s.id === server.id ? server : s)))

    const turn = async (server: GlobalServer, enabled: boolean) => {
        setBusy(server.id)
        put({ ...server, enabled })
        try {
            put(await updateGlobalServer(server.id, { enabled }))
        } catch (e) {
            put(server)
            toast.error(`${server.name} was not changed`, e instanceof Error ? e.message : undefined)
        } finally {
            setBusy(undefined)
        }
    }
    const remove = async (server: GlobalServer) => {
        try {
            // Asked already; the count may have grown since, which the server would ask about again.
            await deleteGlobalServer(server.id, true)
            setServers((all) => all?.filter((s) => s.id !== server.id))
            opener.current = 'new'
            close()
        } catch (e) {
            toast.error(`${server.name} was not deleted`, e instanceof Error ? e.message : undefined)
        }
    }

    const own = kinds?.find((k) => k.id === 'mcp')
    const failed = kindsFailed || serversFailed
    const ready = !!own && !!servers && !failed
    const add = (
        <Button variant="primary" icon="plus" data-opens="new" onClick={() => edit('new')}>
            Add server
        </Button>
    )

    const body = (
        <div className="mx-auto flex w-full max-w-720 flex-col gap-24">
            <p className="type-ui-para text-muted">
                Tools from outside Vizier. A global server is set up once here, then connected to any agent from that agent’s MCP page.
            </p>
            {failed ? (
                <LoadFailed
                    what="MCP servers"
                    onRetry={() => {
                        void reloadKinds()
                        void load()
                    }}
                />
            ) : !ready ? (
                <Skeleton lines={6} />
            ) : (
                <>
                    <InstallSwitchRow
                        className="-mx-16"
                        leading={null}
                        name="Agents can have their own servers"
                        description={
                            own.on
                                ? 'Anyone who manages an agent can add servers to it, including local ones, which run commands on the machine running Vizier.'
                                : 'Agents can only use the global servers below.'
                        }
                        usage={<Usage agents={own.agents} on={own.on} what="their own servers" page="mcp" />}
                        checked={own.on}
                        busy={isSaving(own.id)}
                        switchLabel="Agents can have their own servers"
                        onCheckedChange={(on) => ask(questionFor(own, on), () => void save(own, on))}
                    />
                    <section aria-labelledby="global-servers" className="flex flex-col gap-8 border-t border-border pt-24">
                        <h2 id="global-servers" className="type-ui-strong text-fg">
                            Global servers
                        </h2>
                        {servers.length === 0 ? (
                            <EmptyState
                                icon="mcp"
                                title="No global servers yet"
                                message="Set up a server once, such as GitHub or your own tools, and connect it to as many agents as you like."
                                action={add}
                            />
                        ) : (
                            <div className="-mx-16 flex flex-col">
                                {servers.map((server) => (
                                    <InstallSwitchRow
                                        key={server.id}
                                        leading={<ServerGlyph remote={server.settings.transport === 'http'} />}
                                        name={server.name}
                                        description={server.description || 'No description'}
                                        onOpen={() => edit(server)}
                                        openProps={{ 'data-opens': server.id }}
                                        selected={editing !== 'new' && editing?.id === server.id}
                                        usage={<Usage agents={server.agents} on={server.enabled} what={server.name} page="mcp" />}
                                        checked={server.enabled}
                                        busy={busy === server.id}
                                        switchLabel={`${server.name} on`}
                                        onCheckedChange={(on) => ask(on ? null : turnOffQuestion({ ...server, family: 'mcp' }), () => void turn(server, on))}
                                    />
                                ))}
                            </div>
                        )}
                    </section>
                </>
            )}
        </div>
    )

    return (
        <PageFrame fill title="MCP servers" actions={ready && servers.length > 0 ? add : undefined}>
            {editing === null ? (
                <Scroll>{body}</Scroll>
            ) : (
                <Panes
                    paneWidth={400}
                    paneLabel="Server"
                    phoneOrder="pane-first"
                    stackAt={1280}
                    pane={
                        <section className="flex flex-col gap-16">
                            <PanelHeader title={editing === 'new' ? 'Add global server' : `Edit ${editing.name}`} level={2} onClose={close} />
                            <ServerForm
                                key={editing === 'new' ? 'new' : editing.id}
                                item={editing === 'new' ? undefined : editing}
                                shared={{ agents: editing === 'new' ? 0 : editing.agents.length }}
                                onCancel={close}
                                onDelete={editing === 'new' ? undefined : () => ask(deleteServerQuestion(editing), () => void remove(editing), true)}
                                onSave={async ({ name, description, settings }) => {
                                    const saved = editing === 'new'
                                        ? await createGlobalServer({ name, description, settings })
                                        : await updateGlobalServer(editing.id, { name, description, settings })
                                    // The row has to be there for the focus to land on it.
                                    await load()
                                    opener.current = saved.id
                                    close()
                                }}
                            />
                        </section>
                    }
                >
                    {body}
                </Panes>
            )}
            {dialog}
        </PageFrame>
    )
}

const Scroll = ({ children }: { children: ReactNode }) => (
    <div className="flex min-h-0 flex-1 flex-col overflow-y-auto">
        <div className="flex w-full flex-col px-16 py-20 sm:px-24 sm:py-24">{children}</div>
    </div>
)

function ServerGlyph({ remote }: { remote: boolean }) {
    return (
        <span className="grid size-28 place-items-center rounded-md bg-raised">
            <Icon name={remote ? 'globe' : 'square-terminal'} size={15} tone="muted" title={remote ? 'Remote' : 'Local command'} />
        </span>
    )
}
