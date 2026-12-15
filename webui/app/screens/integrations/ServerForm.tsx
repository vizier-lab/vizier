import { Button, FilterTabs, KeyValueEditor, SwitchRow, TextField, Textarea, type KeyValuePair } from '@vizier/design'
import { useState } from 'react'
import { ApiError } from '../../api/client'
import { mcpCategory } from '../../lib/integrations'

const pairs = (map: unknown): KeyValuePair[] => Object.entries((map as Record<string, string> | undefined) ?? {}).map(([key, value]) => ({ key, value }))

// Masked values the person left alone go back as they came: the server keeps the secret.
const toMap = (list: KeyValuePair[]) => Object.fromEntries(list.filter((p) => p.key.trim()).map((p) => [p.key.trim(), p.value]))

type ServerFields = { command: string; args: string; uri: string; env: KeyValuePair[]; headers: KeyValuePair[] }

/** What the form sends for a server: only the fields of its own transport. */
export function serverSettings(transport: 'http' | 'local', f: ServerFields): Record<string, unknown> {
    if (transport === 'http') return { transport, uri: f.uri.trim(), headers: toMap(f.headers) }
    return { transport, command: f.command.trim(), args: f.args.split('\n').map((a) => a.trim()).filter(Boolean), env: toMap(f.env) }
}

export type ServerValues = { name: string; description: string; settings: Record<string, unknown>; enabled: boolean }

type FormProps = {
    item?: { name: string; description?: string; settings: Record<string, unknown>; enabled: boolean }
    /** A server for the whole install: it has a description, and a switch in its row rather than here. */
    shared?: { agents: number }
    onSave: (values: ServerValues) => Promise<void>
    onCancel: () => void
    onDelete?: () => void
}

export function ServerForm({ item, shared, onSave, onCancel, onDelete }: FormProps) {
    const s = item?.settings ?? {}
    const [transport, setTransport] = useState<'http' | 'local'>(s.transport === 'http' ? 'http' : 'local')
    const [name, setName] = useState(item?.name ?? '')
    const [description, setDescription] = useState(item?.description ?? '')
    const [command, setCommand] = useState(String(s.command ?? ''))
    const [args, setArgs] = useState(((s.args as string[] | undefined) ?? []).join('\n'))
    const [uri, setUri] = useState(String(s.uri ?? ''))
    const [env, setEnv] = useState<KeyValuePair[]>(pairs(s.env))
    const [headers, setHeaders] = useState<KeyValuePair[]>(pairs(s.headers))
    const [enabled, setEnabled] = useState(item?.enabled ?? true)
    const [busy, setBusy] = useState(false)
    const [problem, setProblem] = useState<string>()

    const renamed = !!item && name.trim() !== item.name
    const nameHelp =
        shared && shared.agents > 0 && renamed
            ? `Its tools get new names for ${shared.agents === 1 ? 'the agent' : `the ${shared.agents} agents`} connected to it.`
            : `Its tools are listed under ${mcpCategory(name.trim() || 'name')}.`
    const ready = name.trim() !== '' && (transport === 'http' ? uri.trim() !== '' : command.trim() !== '')

    return (
        <form
            className="flex flex-col gap-16"
            onSubmit={async (e) => {
                e.preventDefault()
                setBusy(true)
                setProblem(undefined)
                try {
                    await onSave({ name: name.trim(), description: description.trim(), settings: serverSettings(transport, { command, args, uri, env, headers }), enabled })
                } catch (err) {
                    setProblem(err instanceof ApiError || err instanceof Error ? err.message : 'It could not be saved.')
                } finally {
                    setBusy(false)
                }
            }}
        >
            <FilterTabs
                aria-label="Server type"
                options={[
                    { value: 'http', label: 'Remote URL' },
                    { value: 'local', label: 'Local command' },
                ]}
                value={transport}
                onChange={setTransport}
            />
            <TextField label="Name" mono value={name} helper={nameHelp} onChange={(e) => setName(e.target.value)} autoFocus />
            {shared && (
                <TextField
                    label="Description"
                    value={description}
                    maxLength={200}
                    placeholder="What it is for"
                    helper="Helps people choose servers for their agents."
                    onChange={(e) => setDescription(e.target.value)}
                />
            )}
            {transport === 'http' ? (
                <>
                    <TextField label="URL" mono value={uri} placeholder="https://example.com/mcp" onChange={(e) => setUri(e.target.value)} />
                    <KeyValueEditor label="Headers" secret value={headers} onChange={setHeaders} addLabel="Add header" />
                    <p className="-mt-8 type-small text-faint">
                        Sent with every request, for a server that wants a key: <code className="type-mono-xs">Authorization</code> = <code className="type-mono-xs">Bearer &lt;token&gt;</code>, or its own header such as <code className="type-mono-xs">X-API-Key</code>.
                    </p>
                </>
            ) : (
                <>
                    <TextField label="Command" mono value={command} placeholder="npx" onChange={(e) => setCommand(e.target.value)} />
                    <Textarea label="Arguments" mono rows={3} value={args} helper="One argument per line." onChange={(e) => setArgs(e.target.value)} />
                    <KeyValueEditor label="Environment" secret value={env} onChange={setEnv} addLabel="Add variable" />
                </>
            )}
            {shared ? (
                <p className="type-small-para text-muted">
                    {transport === 'http'
                        ? 'Connected agents all use this account. Only people who set up integrations for everyone see its URL and headers.'
                        : 'Connected agents all use this account. Only people who set up integrations for everyone see its command and variables. Each agent runs its own copy on the machine running Vizier.'}
                </p>
            ) : (
                <SwitchRow label="Enabled" checked={enabled} onCheckedChange={setEnabled} />
            )}
            {problem && <p className="type-small text-failed-text">{problem}</p>}
            <div className="flex items-center justify-between gap-8">
                <div>
                    {onDelete && (
                        <Button type="button" variant="destructive" icon="trash" onClick={onDelete}>
                            Delete
                        </Button>
                    )}
                </div>
                <div className="flex gap-8">
                    <Button type="button" variant="ghost" onClick={onCancel}>
                        Cancel
                    </Button>
                    <Button type="submit" variant="primary" loading={busy} disabled={!ready}>
                        {item ? 'Save server' : 'Add server'}
                    </Button>
                </div>
            </div>
        </form>
    )
}
