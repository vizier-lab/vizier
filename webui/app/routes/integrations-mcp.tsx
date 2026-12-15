import { Button, EntryRow, FilterTabs, KeyValueEditor, MenuItem, MoreMenu, SettingsFold, Skeleton, Switch, TextField, Textarea, type KeyValuePair } from '@vizier/design'
import { useState } from 'react'
import { useParams } from 'react-router'
import { createIntegration, removeIntegration, updateIntegration, type IntegrationItem } from '../api/endpoints/integrations'
import { mcpCategory, serverState, serversByTrouble, stateDetail } from '../lib/integrations'
import { useIntegrationList } from '../lib/useIntegrationList'
import { InlineForm, RemoveLink } from '../screens/integrations/InlineForm'
import { IntegrationChanges } from '../screens/integrations/IntegrationChanges'
import { ConfirmDialog } from '../screens/shared/ConfirmDialog'
import { FindBar, PageEmpty, PagedGroup, Section, Sections, hit, needsSearch, useListView } from '../screens/shared/Entries'
import { PageFrame } from '../screens/shared/PageFrame'
import { toast } from '../stores/toasts'

const targetOf = (s: Record<string, unknown>) =>
    s.transport === 'http' ? String(s.uri ?? '') : [s.command, ...((s.args as string[] | undefined) ?? [])].filter(Boolean).join(' ')

/** Where a server stands: how many tools it brings, or why it brings none. */
function standing(item: IntegrationItem): { fact: string; tone?: 'failed' | 'waiting' } {
    switch (serverState(item.status, item.enabled)) {
        case 'disabled':
            return { fact: 'Off' }
        case 'failed':
            return { fact: 'Not reachable', tone: 'failed' }
        case 'reconnecting':
            return { fact: 'Connecting', tone: 'waiting' }
        case 'connected': {
            const tools = item.status.state === 'running' ? item.status.tools : undefined
            return { fact: tools == null ? 'Connected' : tools === 1 ? '1 tool' : `${tools} tools` }
        }
    }
}

/** The agent's MCP servers: one row each, which opens to change it. The ones that are down come first. */
export default function IntegrationsMcp() {
    const { agentId = '' } = useParams()
    const { data, error, reload } = useIntegrationList(agentId, 'mcp')
    const view = useListView()
    const [adding, setAdding] = useState(false)
    const [changes, setChanges] = useState(false)
    const [deleting, setDeleting] = useState<IntegrationItem | null>(null)
    // Counted per server, so a saved form starts again from what the server kept.
    const [saves, setSaves] = useState<Record<string, number>>({})

    const change = async (what: Promise<unknown>, failure: string) => {
        try {
            await what
            await reload()
        } catch (e) {
            toast.error(failure, e instanceof Error ? e.message : undefined)
        }
    }

    const row = (item: IntegrationItem) => {
        const { fact, tone } = standing(item)
        const detail = stateDetail(item.status)
        return (
            <EntryRow
                key={item.id}
                mono
                name={item.name}
                fact={fact}
                tone={tone}
                off={!item.enabled}
                action={<Switch checked={item.enabled} disabled={!item.can_edit} aria-label={`${item.name} on`} onCheckedChange={(enabled) => void change(updateIntegration(item.id, { enabled }), 'Couldn’t change the server')} />}
            >
                {item.enabled && detail && <p className="type-ui break-words text-failed-text">{detail}</p>}
                {item.can_edit ? (
                    <ServerForm
                        key={saves[item.id] ?? 0}
                        item={item}
                        onDelete={() => setDeleting(item)}
                        onSave={async (name, settings) => {
                            await updateIntegration(item.id, { name, settings })
                            await reload()
                            setSaves((s) => ({ ...s, [item.id]: (s[item.id] ?? 0) + 1 }))
                            toast.success(`${name} saved`)
                        }}
                    />
                ) : (
                    <p className="type-mono-sm break-words text-muted">{targetOf(item.settings)}</p>
                )}
            </EntryRow>
        )
    }

    const items = serversByTrouble(data?.items ?? [])
    const add = data?.can_manage && !adding && (
        <Button variant="primary" icon="plus" onClick={() => setAdding(true)}>
            Add server
        </Button>
    )
    const list = <PagedGroup label="MCP servers" items={items.filter((i) => hit(view.q, i.name, targetOf(i.settings)))} render={row} page={view.page} onPage={view.setPage} />

    return (
        <PageFrame
            title="MCP servers"
            width="column"
            actions={
                items.length > 0 && (
                    <>
                        {add}
                        <MoreMenu label="More for MCP servers">
                            <MenuItem label="Recent changes" onClick={() => setChanges(true)} />
                        </MoreMenu>
                    </>
                )
            }
        >
            {error && !data ? (
                <PageEmpty kind="error" title="Couldn’t load the servers" message={error.message} />
            ) : !data ? (
                <Skeleton lines={4} />
            ) : items.length === 0 && !adding ? (
                <PageEmpty kind="empty" icon="mcp" title="No MCP servers" message="An MCP server gives the agent more tools: files, databases, other services." action={add} />
            ) : (
                <>
                    {adding && (
                        <div className="pb-24">
                            <Sections>
                                <Section title="New server" description="Its tools join the agent’s own.">
                                    <ServerForm
                                        onCancel={() => setAdding(false)}
                                        onSave={async (name, settings) => {
                                            await createIntegration(agentId, { kind: 'mcp', name, settings, enabled: true })
                                            setAdding(false)
                                            await reload()
                                        }}
                                    />
                                </Section>
                            </Sections>
                        </div>
                    )}
                    {(needsSearch(items.length) || view.q) && <FindBar label="Search servers" value={view.q} onValueChange={view.setQ} />}
                    {items.length > 0 && list}
                </>
            )}

            <IntegrationChanges agentId={agentId} open={changes} onClose={() => setChanges(false)} />
            <ConfirmDialog
                open={deleting !== null}
                title={`${deleting?.legacy_linked ? 'Unlink' : 'Delete'} ${deleting?.name ?? 'server'}?`}
                message="The agent loses this server’s tools from the next turn."
                confirmLabel={deleting?.legacy_linked ? 'Unlink' : 'Delete server'}
                onConfirm={() => {
                    const target = deleting
                    setDeleting(null)
                    if (target) void change(removeIntegration(agentId, target.id), 'Couldn’t remove the server')
                }}
                onCancel={() => setDeleting(null)}
            />
        </PageFrame>
    )
}

const pairs = (map: unknown): KeyValuePair[] => Object.entries((map as Record<string, string> | undefined) ?? {}).map(([key, value]) => ({ key, value }))

// Masked values the person left alone go back as they came: the server keeps the secret.
const toMap = (list: KeyValuePair[]) => Object.fromEntries(list.filter((p) => p.key.trim()).map((p) => [p.key.trim(), p.value]))

type FormProps = {
    item?: IntegrationItem
    onSave: (name: string, settings: Record<string, unknown>) => Promise<void>
    onCancel?: () => void
    onDelete?: () => void
}

function ServerForm({ item, onSave, onCancel, onDelete }: FormProps) {
    const s = item?.settings ?? {}
    const [transport, setTransport] = useState<'http' | 'local'>(!item || s.transport === 'http' ? 'http' : 'local')
    const [name, setName] = useState(item?.name ?? '')
    const [command, setCommand] = useState(String(s.command ?? ''))
    const [args, setArgs] = useState(((s.args as string[] | undefined) ?? []).join('\n'))
    const [uri, setUri] = useState(String(s.uri ?? ''))
    const [env, setEnv] = useState<KeyValuePair[]>(pairs(s.env))
    const [headers, setHeaders] = useState<KeyValuePair[]>(pairs(s.headers))

    const remote = transport === 'http'
    const settings = remote
        ? { transport, uri: uri.trim(), headers: toMap(headers) }
        : { transport, command: command.trim(), args: args.split('\n').map((a) => a.trim()).filter(Boolean), env: toMap(env) }
    const secrets = remote ? headers.length : env.length
    const category = mcpCategory(name.trim())

    return (
        <InlineForm
            submit={item ? 'Save' : 'Add server'}
            ready={name.trim() !== '' && (remote ? uri : command).trim() !== ''}
            onSave={() => onSave(name.trim(), settings)}
            onCancel={onCancel}
            end={onDelete && <RemoveLink onClick={onDelete}>{item?.legacy_linked ? 'Unlink server' : 'Delete server'}</RemoveLink>}
        >
            {(problem) => (
                <>
                    {!item && (
                        <FilterTabs
                            aria-label="Server type"
                            className="self-start"
                            options={[
                                { value: 'http', label: 'Remote URL' },
                                { value: 'local', label: 'Local command' },
                            ]}
                            value={transport}
                            onChange={setTransport}
                        />
                    )}
                    <TextField
                        label="Name"
                        mono
                        value={name}
                        helper={category !== name.trim() ? `Its tools are listed under ${category}, because ${name.trim()} is already a group of tools.` : undefined}
                        onChange={(e) => setName(e.target.value)}
                        autoFocus={!item}
                    />
                    {remote ? (
                        <TextField label="URL" mono value={uri} placeholder="https://example.com/mcp" onChange={(e) => setUri(e.target.value)} />
                    ) : (
                        <>
                            <TextField label="Command" mono value={command} placeholder="npx" onChange={(e) => setCommand(e.target.value)} />
                            <Textarea label="Arguments" mono rows={3} value={args} helper="One argument per line." onChange={(e) => setArgs(e.target.value)} />
                        </>
                    )}
                    <SettingsFold label={remote ? 'Headers' : 'Environment'} summary={secrets === 0 ? 'None' : String(secrets)}>
                        {remote ? (
                            <>
                                <KeyValueEditor label="Headers" secret value={headers} onChange={setHeaders} addLabel="Add header" />
                                <p className="type-small text-faint">
                                    Sent with every request, for a server that wants a key: <code className="type-mono-xs">Authorization</code> with <code className="type-mono-xs">Bearer &lt;token&gt;</code>, or its own header such as <code className="type-mono-xs">X-API-Key</code>.
                                </p>
                            </>
                        ) : (
                            <KeyValueEditor label="Environment" secret value={env} onChange={setEnv} addLabel="Add variable" />
                        )}
                    </SettingsFold>
                    {problem && <p role="alert" className="type-small text-failed-text">{problem}</p>}
                </>
            )}
        </InlineForm>
    )
}
