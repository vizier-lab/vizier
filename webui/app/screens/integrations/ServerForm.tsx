import { Button, Dialog, FilterTabs, KeyValueEditor, SettingsFold, TextField, Textarea, type KeyValuePair, type KeyValueRow } from '@vizier/design'
import { useState, type ReactNode } from 'react'
import { mcpCategory } from '../../lib/integrations'
import { holdsRef } from '../../lib/secretRefs'
import { SecretPick, secretNote } from '../secrets/SecretInput'
import { lockReason, useSecretSource } from '../secrets/SecretsProvider'
import { DeleteButton } from '../shared/Entries'

const pairs = (map: unknown): KeyValuePair[] => Object.entries((map as Record<string, string> | undefined) ?? {}).map(([key, value]) => ({ key, value }))

// Masked values the person left alone go back as they came: the server keeps the secret.
const toMap = (list: KeyValuePair[]) => Object.fromEntries(list.filter((p) => p.key.trim()).map((p) => [p.key.trim(), p.value]))

type Entered = { command: string; args: string; uri: string; env: KeyValuePair[]; headers: KeyValuePair[] }
export type ServerEntered = Entered & { transport: 'http' | 'local' }

/** A server's settings as its fields show them. */
export const serverEntered = (s: Record<string, unknown>, transport: 'http' | 'local'): ServerEntered => ({
    transport,
    command: String(s.command ?? ''),
    args: ((s.args as string[] | undefined) ?? []).join('\n'),
    uri: String(s.uri ?? ''),
    env: pairs(s.env),
    headers: pairs(s.headers),
})

/** How a server is reached, and what goes with every request to it. `children` sit after the kind. */
export function ServerFields({ value, onChange, fixed, children }: { value: ServerEntered; onChange: (next: ServerEntered) => void; /** It can't become the other kind. */ fixed?: boolean; children?: ReactNode }) {
    const set = (patch: Partial<ServerEntered>) => onChange({ ...value, ...patch })
    const remote = value.transport === 'http'
    const secrets = remote ? value.headers : value.env
    const source = useSecretSource()
    // Taking the secret out unlocks the rest, in this same form.
    const locked = lockReason(source, 'this server', secrets.map((p) => p.value))
    const rows = {
        secret: true,
        isPlain: holdsRef,
        note: (pair: KeyValuePair) => secretNote(pair.value, source?.whose),
        action: source?.canUse ? ({ pair, input, setValue }: KeyValueRow) => <SecretPick value={pair.value} onChange={setValue} input={input} /> : undefined,
        readOnly: !!locked,
        canRemove: (pair: KeyValuePair) => holdsRef(pair.value),
    }
    return (
        <>
            {!fixed && !locked && (
                <FilterTabs
                    aria-label="Server type"
                    className="self-start"
                    options={[
                        { value: 'http', label: 'Remote URL' },
                        { value: 'local', label: 'Local command' },
                    ]}
                    value={value.transport}
                    onChange={(transport) => set({ transport })}
                />
            )}
            {children}
            {remote ? (
                <TextField label="URL" mono locked={!!locked} helper={locked} value={value.uri} placeholder="https://example.com/mcp" onChange={(e) => set({ uri: e.target.value })} />
            ) : (
                <>
                    <TextField label="Command" mono locked={!!locked} helper={locked} value={value.command} placeholder="npx" onChange={(e) => set({ command: e.target.value })} />
                    <Textarea label="Arguments" mono rows={3} readOnly={!!locked} value={value.args} helper="One argument per line." onChange={(e) => set({ args: e.target.value })} />
                </>
            )}
            <SettingsFold label={remote ? 'Headers' : 'Environment'} defaultOpen={secrets.some((p) => holdsRef(p.value))} summary={secrets.length === 0 ? 'None' : String(secrets.length)}>
                {remote ? (
                    <div className="flex flex-col gap-10">
                        <KeyValueEditor {...rows} label="Headers" value={value.headers} onChange={(headers) => set({ headers })} addLabel="Add header" />
                        <p className="type-small text-faint">
                            Sent with every request, for a server that wants a key: <code className="type-mono-xs">Authorization</code> = <code className="type-mono-xs">Bearer &lt;token&gt;</code>, or its own header such as <code className="type-mono-xs">X-API-Key</code>.
                        </p>
                    </div>
                ) : (
                    <KeyValueEditor {...rows} label="Environment" value={value.env} onChange={(env) => set({ env })} addLabel="Add variable" />
                )}
            </SettingsFold>
        </>
    )
}

/** What the form sends for a server: only the fields of its own transport. */
export function serverSettings(transport: 'http' | 'local', f: Entered): Record<string, unknown> {
    if (transport === 'http') return { transport, uri: f.uri.trim(), headers: toMap(f.headers) }
    return { transport, command: f.command.trim(), args: f.args.split('\n').map((a) => a.trim()).filter(Boolean), env: toMap(f.env) }
}

export type ServerValues = { name: string; description: string; settings: Record<string, unknown> }

/** A server as the form starts from it. */
export type EditedServer = { name: string; description?: string; settings: Record<string, unknown> }

type FormProps = {
    item?: EditedServer
    /** A server for the whole install: it has a description, and this many agents are connected to it. */
    shared?: { agents: number }
    /** Why it is not answering, as of when the form opened. */
    failure?: string
    removeLabel?: string
    onSave: (values: ServerValues) => Promise<void>
    onCancel: () => void
    onRemove?: () => void
}

/** An MCP server's fields, in the popup that adds or changes one: an agent's own, or a global one. */
export function ServerForm({ item, shared, failure, removeLabel = 'Delete server', onSave, onCancel, onRemove }: FormProps) {
    const s = item?.settings ?? {}
    const [server, setServer] = useState(() => serverEntered(s, item && s.transport !== 'http' ? 'local' : 'http'))
    const [name, setName] = useState(item?.name ?? '')
    const [description, setDescription] = useState(item?.description ?? '')
    const [busy, setBusy] = useState(false)
    const [problem, setProblem] = useState<string>()

    const remote = server.transport === 'http'
    const typed = name.trim()
    const ready = typed !== '' && (remote ? server.uri : server.command).trim() !== ''
    const category = mcpCategory(typed)
    const agents = shared?.agents ?? 0
    const nameHelp =
        agents > 0 && item && typed !== item.name
            ? `Its tools get new names for ${agents === 1 ? 'the agent' : `the ${agents} agents`} connected to it.`
            : category !== typed
              ? `Its tools are listed under ${category}, because ${typed} is already a group of tools.`
              : undefined

    return (
        <form
            className="flex min-w-0 flex-col gap-16"
            onSubmit={async (e) => {
                e.preventDefault()
                if (!ready || busy) return
                setBusy(true)
                setProblem(undefined)
                try {
                    await onSave({ name: typed, description: description.trim(), settings: serverSettings(server.transport, server) })
                } catch (err) {
                    setProblem(err instanceof Error && err.message ? err.message : 'It could not be saved.')
                } finally {
                    setBusy(false)
                }
            }}
        >
            {failure && <p className="type-ui-para break-words text-failed-text">{failure}</p>}
            <ServerFields value={server} onChange={setServer}>
            <TextField label="Name" mono value={name} helper={nameHelp} onChange={(e) => setName(e.target.value)} autoFocus={!item} />
            {shared && (
                <TextField label="Description" value={description} maxLength={200} helper="Helps people choose servers for their agents." onChange={(e) => setDescription(e.target.value)} />
            )}
            </ServerFields>
            {shared && (
                <p className="type-small-para text-muted">
                    {remote
                        ? 'Connected agents all use this account. Only people who set up integrations for everyone see its URL and headers.'
                        : 'Connected agents all use this account. Only people who set up integrations for everyone see its command and variables. Each agent runs its own copy on the machine running Vizier.'}
                </p>
            )}
            {problem && <p role="alert" className="type-small text-failed-text">{problem}</p>}
            <div className="flex flex-wrap items-center gap-8 pt-4">
                {onRemove && <DeleteButton size="md" className="mr-auto" onClick={onRemove}>{removeLabel}</DeleteButton>}
                <span className="ml-auto flex gap-8">
                    <Button type="button" variant="ghost" onClick={onCancel}>
                        Cancel
                    </Button>
                    <Button type="submit" variant="primary" loading={busy} disabled={!ready}>
                        {item ? 'Save' : 'Add server'}
                    </Button>
                </span>
            </div>
        </form>
    )
}

type DialogProps<T extends EditedServer> = Pick<FormProps, 'shared' | 'failure' | 'removeLabel' | 'onSave' | 'onRemove'> & {
    /** The server being changed, `new` to add one, or nothing: closed. */
    editing: T | 'new' | null
    onClose: () => void
    /** In place of the form, for a server that can only be removed. */
    note?: ReactNode
}

export function ServerDialog<T extends EditedServer>({ editing, onClose, note, onRemove, removeLabel, ...form }: DialogProps<T>) {
    const item = editing === 'new' || editing === null ? undefined : editing
    return (
        <Dialog
            open={editing !== null}
            size="form"
            title={item ? `Edit ${item.name}` : form.shared ? 'Add global server' : 'Add server'}
            confirmLabel=""
            onConfirm={() => {}}
            onCancel={onClose}
        >
            {editing !== null &&
                (note ? (
                    <>
                        {note}
                        {onRemove && (
                            <div className="flex">
                                <DeleteButton className="mr-auto" onClick={onRemove}>{removeLabel ?? 'Delete server'}</DeleteButton>
                            </div>
                        )}
                    </>
                ) : (
                    <ServerForm {...form} item={item} removeLabel={removeLabel} onRemove={item && onRemove} onCancel={onClose} />
                ))}
        </Dialog>
    )
}
