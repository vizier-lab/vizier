import { Button, FilterTabs, KeyValueEditor, SettingsFold, SwitchRow, TextField, Textarea, type KeyValuePair } from '@vizier/design'
import { useState, type ReactNode } from 'react'
import { ApiError } from '../../api/client'
import { mcpCategory } from '../../lib/integrations'

const pairs = (map: unknown): KeyValuePair[] => Object.entries((map as Record<string, string> | undefined) ?? {}).map(([key, value]) => ({ key, value }))

// Masked values the person left alone go back as they came: the server keeps the secret.
const toMap = (list: KeyValuePair[]) => Object.fromEntries(list.filter((p) => p.key.trim()).map((p) => [p.key.trim(), p.value]))

type Entered = { command: string; args: string; uri: string; env: KeyValuePair[]; headers: KeyValuePair[] }

/** What the form sends for a server: only the fields of its own transport. */
export function serverSettings(transport: 'http' | 'local', f: Entered): Record<string, unknown> {
    if (transport === 'http') return { transport, uri: f.uri.trim(), headers: toMap(f.headers) }
    return { transport, command: f.command.trim(), args: f.args.split('\n').map((a) => a.trim()).filter(Boolean), env: toMap(f.env) }
}

export type ServerValues = { name: string; description: string; settings: Record<string, unknown> }

type Transport = 'http' | 'local'

/** What is typed into a server's form, from what it has now. */
export function useServerDraft(item?: { name: string; settings: Record<string, unknown> }, first: Transport = 'local') {
    const s = item?.settings ?? {}
    const [draft, setDraft] = useState(() => ({
        transport: item ? (s.transport === 'http' ? 'http' : 'local') : first,
        name: item?.name ?? '',
        command: String(s.command ?? ''),
        args: ((s.args as string[] | undefined) ?? []).join('\n'),
        uri: String(s.uri ?? ''),
        env: pairs(s.env),
        headers: pairs(s.headers),
    }))
    const { transport, name, ...fields } = draft
    return {
        draft,
        change: (next: Partial<typeof draft>) => setDraft((d) => ({ ...d, ...next })),
        settings: serverSettings(transport, fields),
        ready: name.trim() !== '' && (transport === 'http' ? fields.uri : fields.command).trim() !== '',
    }
}

type FieldsProps = Pick<ReturnType<typeof useServerDraft>, 'draft' | 'change'> & {
    nameHelp?: string
    /** An existing server on the agent's page keeps its type and opens its headers on demand. */
    fixedType?: boolean
    foldSecrets?: boolean
    autoFocus?: boolean
    /** Between the name and where the server is. */
    children?: ReactNode
}

/** A server's fields, for one agent's server and for one the whole install shares. */
export function ServerFields({ draft, change, nameHelp, fixedType, foldSecrets, autoFocus, children }: FieldsProps) {
    const remote = draft.transport === 'http'
    const secrets = remote ? draft.headers : draft.env
    const editor = remote ? (
        <>
            <KeyValueEditor label="Headers" secret value={draft.headers} onChange={(headers) => change({ headers })} addLabel="Add header" />
            <p className="-mt-8 type-small text-faint">
                Sent with every request, for a server that wants a key: <code className="type-mono-xs">Authorization</code> = <code className="type-mono-xs">Bearer &lt;token&gt;</code>, or its own header such as <code className="type-mono-xs">X-API-Key</code>.
            </p>
        </>
    ) : (
        <KeyValueEditor label="Environment" secret value={draft.env} onChange={(env) => change({ env })} addLabel="Add variable" />
    )
    return (
        <>
            {!fixedType && (
                <FilterTabs
                    aria-label="Server type"
                    className={foldSecrets ? 'self-start' : undefined}
                    options={[
                        { value: 'http', label: 'Remote URL' },
                        { value: 'local', label: 'Local command' },
                    ]}
                    value={draft.transport}
                    onChange={(transport) => change({ transport })}
                />
            )}
            <TextField label="Name" mono value={draft.name} helper={nameHelp} onChange={(e) => change({ name: e.target.value })} autoFocus={autoFocus} />
            {children}
            {remote ? (
                <TextField label="URL" mono value={draft.uri} placeholder="https://example.com/mcp" onChange={(e) => change({ uri: e.target.value })} />
            ) : (
                <>
                    <TextField label="Command" mono value={draft.command} placeholder="npx" onChange={(e) => change({ command: e.target.value })} />
                    <Textarea label="Arguments" mono rows={3} value={draft.args} helper="One argument per line." onChange={(e) => change({ args: e.target.value })} />
                </>
            )}
            {foldSecrets ? (
                <SettingsFold label={remote ? 'Headers' : 'Environment'} summary={secrets.length === 0 ? 'None' : String(secrets.length)}>
                    {editor}
                </SettingsFold>
            ) : (
                editor
            )}
        </>
    )
}

type FormProps = {
    item?: { name: string; description?: string; settings: Record<string, unknown> }
    /** How many agents are connected to it. */
    agents: number
    onSave: (values: ServerValues) => Promise<void>
    onCancel: () => void
    onDelete?: () => void
}

/** A server for the whole install, in Settings: it has a description, and its switch is in its row. */
export function ServerForm({ item, agents, onSave, onCancel, onDelete }: FormProps) {
    const { draft, change, settings, ready } = useServerDraft(item)
    const { transport, name } = draft
    const [description, setDescription] = useState(item?.description ?? '')
    const [busy, setBusy] = useState(false)
    const [problem, setProblem] = useState<string>()

    const renamed = !!item && name.trim() !== item.name
    const nameHelp =
        agents > 0 && renamed
            ? `Its tools get new names for ${agents === 1 ? 'the agent' : `the ${agents} agents`} connected to it.`
            : `Its tools are listed under ${mcpCategory(name.trim() || 'name')}.`

    return (
        <form
            className="flex flex-col gap-16"
            onSubmit={async (e) => {
                e.preventDefault()
                setBusy(true)
                setProblem(undefined)
                try {
                    await onSave({ name: name.trim(), description: description.trim(), settings })
                } catch (err) {
                    setProblem(err instanceof ApiError || err instanceof Error ? err.message : 'It could not be saved.')
                } finally {
                    setBusy(false)
                }
            }}
        >
            <ServerFields draft={draft} change={change} nameHelp={nameHelp} autoFocus>
                <TextField
                    label="Description"
                    value={description}
                    maxLength={200}
                    placeholder="What it is for"
                    helper="Helps people choose servers for their agents."
                    onChange={(e) => setDescription(e.target.value)}
                />
            </ServerFields>
            <p className="type-small-para text-muted">
                {transport === 'http'
                    ? 'Connected agents all use this account. Only people who set up integrations for everyone see its URL and headers.'
                    : 'Connected agents all use this account. Only people who set up integrations for everyone see its command and variables. Each agent runs its own copy on the machine running Vizier.'}
            </p>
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
