import { Button, Dialog, EntryList, EntryRow, MenuDivider, MenuItem, MoreMenu, Notice, Skeleton, TextField } from '@vizier/design'
import { useCallback, useState } from 'react'
import { useParams } from 'react-router'
import { ApiError } from '../api/client'
import { createSecret, deleteSecret, listSecretEvents, replaceSecret, type SecretItem } from '../api/endpoints/secrets'
import { usePagedList } from '../lib/usePagedList'
import { ConfirmDialog } from '../screens/shared/ConfirmDialog'
import { ChangeLog } from '../screens/shared/ChangeLog'
import { Changes, FindBar, NothingMatched, PageEmpty, Pager, needsSearch } from '../screens/shared/Entries'
import { PageFrame } from '../screens/shared/PageFrame'
import { useAgents } from '../stores/agents'
import { toast } from '../stores/toasts'

const NAME_RULE = "1–128 characters: letters, digits, '.', '_' or '-'."
const VALUE_RULE = '8–65,536 bytes. You won’t be able to view it again.'
const NAME_PATTERN = /^[A-Za-z0-9._-]{1,128}$/
const MIN_VALUE_BYTES = 8
const MAX_VALUE_BYTES = 65_536

const messageOf = (e: unknown, fallback: string) => (e instanceof Error && e.message ? e.message : fallback)

/** Bytes, not characters: the server counts the stored UTF-8 exactly. */
const byteLength = (value: string) => new TextEncoder().encode(value).length

/**
 * An agent's secrets: names and masks, with who changed them one step away. No screen ever holds a
 * value — create and replace send one and forget it, and nothing here can reveal it.
 */
export default function Secrets() {
    const { agentId = '' } = useParams()
    const list = usePagedList<SecretItem>(`/agents/${agentId}/secrets`, { sort: 'name' })
    const agentName = useAgents((s) => s.agents.find((a) => a.agent_id === agentId)?.name) ?? agentId
    const [changes, setChanges] = useState(false)
    const [creating, setCreating] = useState(false)
    const [replacing, setReplacing] = useState<SecretItem | null>(null)
    const [deleting, setDeleting] = useState<SecretItem | null>(null)
    const [deleteBusy, setDeleteBusy] = useState(false)
    const [deleteError, setDeleteError] = useState<string>()

    const loadChanges = useCallback(async () => {
        const { items } = await listSecretEvents(agentId, 100)
        return {
            items: items.map((e) => ({
                id: e.id,
                actor: e.actor_name,
                at: e.at,
                text: (
                    <>
                        {e.action} <span className="type-code">{e.name}</span>
                    </>
                ),
            })),
        }
    }, [agentId])

    const forbidden = list.error instanceof ApiError && list.error.status === 403

    const cancelDelete = () => {
        if (deleteBusy) return
        setDeleting(null)
        setDeleteError(undefined)
    }

    const confirmDelete = async () => {
        const target = deleting
        if (!target) return
        setDeleteBusy(true)
        setDeleteError(undefined)
        try {
            await deleteSecret(agentId, target.name)
            setDeleting(null)
            toast.success(`Secret “${target.name}” deleted`)
            list.reload()
        } catch (e) {
            setDeleteError(messageOf(e, 'The secret could not be deleted.'))
        } finally {
            setDeleteBusy(false)
        }
    }

    const total = list.data?.total ?? 0
    const searching = list.state.q !== '' || list.search !== ''
    const add = (
        <Button variant="primary" icon="plus" onClick={() => setCreating(true)}>
            Add secret
        </Button>
    )

    return (
        <PageFrame
            title="Secrets"
            width="column"
            actions={
                (total > 0 || searching) && (
                    <>
                        {add}
                        <MoreMenu label="More for Secrets">
                            <MenuItem label="Recent changes" onClick={() => setChanges(true)} />
                        </MoreMenu>
                    </>
                )
            }
        >
            {forbidden ? (
                <PageEmpty
                    kind="error"
                    icon="lock"
                    title="You can’t manage this agent’s secrets"
                    message="Secrets require the “Manage every agent’s secrets” or “Manage secrets of agents they own” permission."
                />
            ) : list.error && !list.data ? (
                <PageEmpty kind="error" title="Couldn’t load the secrets" message={list.error.message} />
            ) : !list.data ? (
                <Skeleton lines={4} />
            ) : total === 0 && !searching ? (
                <PageEmpty
                    kind="empty"
                    icon="key"
                    title="No secrets yet"
                    message="Store a credential this agent needs. It can read it from a script; neither you nor the model can see it again."
                    action={add}
                />
            ) : (
                <>
                    {(searching || needsSearch(total)) && <FindBar label="Search secrets" value={list.search} onValueChange={list.setSearch} />}
                    {total === 0 ? (
                        <NothingMatched />
                    ) : (
                        <EntryList aria-label="Secrets" className="mt-0 mb-0">
                            {list.data.items.map((secret) => (
                                <EntryRow
                                    key={secret.name}
                                    mono
                                    name={secret.name}
                                    fact={<span className="type-mono-sm">{secret.masked}</span>}
                                    action={
                                        <MoreMenu label={`More for ${secret.name}`} size="sm">
                                            <MenuItem label="Replace value" onClick={() => setReplacing(secret)} />
                                            <MenuDivider />
                                            <MenuItem label="Delete" tone="danger" onClick={() => setDeleting(secret)} />
                                        </MoreMenu>
                                    }
                                />
                            ))}
                        </EntryList>
                    )}
                    <Pager page={list.state.page} total={total} onPage={list.setPage} />
                    <p className="pt-16 type-small text-faint">{agentName} can use these in a script without seeing them.</p>
                </>
            )}

            <Changes open={changes} onClose={() => setChanges(false)} title="Recent changes">
                <ChangeLog load={loadChanges} empty="Nothing has changed yet. Every save and deletion is recorded here, with who made it." />
            </Changes>

            <Dialog open={creating} title="Add secret" confirmLabel="" onConfirm={() => {}} onCancel={() => setCreating(false)}>
                {creating && (
                    <SecretForm
                        mode="create"
                        onCancel={() => setCreating(false)}
                        onSave={async (name, value) => {
                            const write = await createSecret(agentId, name, value)
                            setCreating(false)
                            toast.success(`Secret “${write.secret.name}” ${write.status === 'created' ? 'created' : 'replaced'}`)
                            list.reload()
                        }}
                    />
                )}
            </Dialog>

            <Dialog open={replacing !== null} title="Replace secret" confirmLabel="" onConfirm={() => {}} onCancel={() => setReplacing(null)}>
                {replacing && (
                    <SecretForm
                        mode="replace"
                        name={replacing.name}
                        message="The next retrieval sees the new value. The agent is not restarted and a running turn is not interrupted."
                        onCancel={() => setReplacing(null)}
                        onSave={async (name, value) => {
                            await replaceSecret(agentId, name, value)
                            setReplacing(null)
                            toast.success(`Secret “${name}” replaced`)
                            list.reload()
                        }}
                    />
                )}
            </Dialog>

            <ConfirmDialog
                open={deleting !== null}
                title={`Delete “${deleting?.name ?? ''}”?`}
                message={`The agent’s next retrieval of this name returns not_found. This cannot be undone.`}
                confirmLabel="Delete secret"
                busy={deleteBusy}
                error={deleteError}
                onConfirm={() => void confirmDelete()}
                onCancel={cancelDelete}
            />
        </PageFrame>
    )
}

type FormProps = {
    mode: 'create' | 'replace'
    /** Fixed in replace mode. */
    name?: string
    message?: string
    onCancel: () => void
    onSave: (name: string, value: string) => Promise<void>
}

/** The create and replace forms differ only in the name field and the sentence above it. */
function SecretForm({ mode, name: fixedName, message, onCancel, onSave }: FormProps) {
    const [name, setName] = useState(fixedName ?? '')
    const [value, setValue] = useState('')
    const [busy, setBusy] = useState(false)
    const [problem, setProblem] = useState<string>()
    const [problemOn, setProblemOn] = useState<'name' | 'value'>('value')

    const nameOk = NAME_PATTERN.test(name)
    const valueOk = byteLength(value) >= MIN_VALUE_BYTES && byteLength(value) <= MAX_VALUE_BYTES
    const canSave = nameOk && valueOk && !busy

    const submit = async () => {
        setBusy(true)
        setProblem(undefined)
        try {
            // The value is sent exactly as typed: the server stores it without trimming.
            await onSave(mode === 'replace' ? (fixedName ?? name) : name, value)
        } catch (e) {
            const text = messageOf(e, 'The secret could not be saved.')
            setProblem(text)
            // The server states which rule failed; put that under the field it names.
            setProblemOn(text.toLowerCase().includes('name') ? 'name' : 'value')
        } finally {
            setBusy(false)
        }
    }

    return (
        <form
            className="flex flex-col gap-16"
            onSubmit={(e) => {
                e.preventDefault()
                if (canSave) void submit()
            }}
        >
            {message && <p className="type-small-para text-muted">{message}</p>}
            {problem && <Notice tone="failed" title="It wasn’t saved">{problem}</Notice>}
            <TextField
                label="Name"
                mono
                locked={mode === 'replace'}
                readOnly={mode === 'replace'}
                value={name}
                autoComplete="off"
                spellCheck={false}
                helper={problem && problemOn === 'name' ? problem : NAME_RULE}
                invalid={!!problem && problemOn === 'name'}
                autoFocus={mode === 'create'}
                onChange={(e) => setName(e.target.value)}
            />
            <TextField
                label="Value"
                type="password"
                autoComplete="off"
                spellCheck={false}
                value={value}
                helper={problem && problemOn === 'value' ? problem : VALUE_RULE}
                invalid={!!problem && problemOn === 'value'}
                autoFocus={mode === 'replace'}
                onChange={(e) => setValue(e.target.value)}
            />
            <div className="flex justify-end gap-10">
                <Button type="button" variant="ghost" onClick={onCancel} disabled={busy}>
                    Cancel
                </Button>
                <Button type="submit" variant="primary" loading={busy} disabled={!canSave}>
                    {mode === 'create' ? 'Add secret' : 'Replace value'}
                </Button>
            </div>
        </form>
    )
}
