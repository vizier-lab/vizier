import { Button, Dialog, EntryList, EntryRow, MenuDivider, MenuItem, MoreMenu, Skeleton } from '@vizier/design'
import { useCallback, useState } from 'react'
import { ApiError } from '../../api/client'
import type { SecretItem, SecretStore } from '../../api/endpoints/secrets'
import { usePagedList } from '../../lib/usePagedList'
import { usedBy, usesOf } from '../../lib/secretUses'
import { ConfirmDialog } from '../shared/ConfirmDialog'
import { ChangeLog } from '../shared/ChangeLog'
import { Changes, FindBar, NothingMatched, PageEmpty, Pager, needsSearch } from '../shared/Entries'
import { PageFrame } from '../shared/PageFrame'
import { toast } from '../../stores/toasts'
import { SecretForm, messageOf } from './SecretForm'

type Props = {
    store: SecretStore
    /** "Secrets", "Global secrets". */
    title: string
    /** What someone reads who may not manage these. */
    refused: { title: string; message: string }
    /** What they are for, while there are none. */
    empty: string
    /** Under the list. */
    note: string
    /** What a new value does, above the form that replaces one. */
    replacing: string
    /** What deleting one does that no connection uses. */
    unused: string
}

/**
 * Secrets and who changed them: an agent's, or the install's. No screen ever holds a stored value:
 * create and replace send one and forget it, and nothing here can reveal it.
 */
export function SecretList({ store, title, refused, empty, note, replacing: replacingMessage, unused }: Props) {
    const list = usePagedList<SecretItem>(store.path, { sort: 'name' })
    const [changes, setChanges] = useState(false)
    const [creating, setCreating] = useState(false)
    const [replacing, setReplacing] = useState<SecretItem | null>(null)
    const [deleting, setDeleting] = useState<SecretItem | null>(null)
    const [deleteBusy, setDeleteBusy] = useState(false)
    const [deleteError, setDeleteError] = useState<string>()

    const loadChanges = useCallback(async () => {
        const { items } = await store.events(100)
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
    }, [store])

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
            await store.remove(target.name)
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
            title={title}
            width="column"
            actions={
                (total > 0 || searching) && (
                    <>
                        {add}
                        <MoreMenu label={`More for ${title}`}>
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
                    title={refused.title}
                    message={refused.message}
                />
            ) : list.error && !list.data ? (
                <PageEmpty kind="error" title="Couldn’t load the secrets" message={list.error.message} />
            ) : !list.data ? (
                <Skeleton variant="rows" />
            ) : total === 0 && !searching ? (
                <PageEmpty
                    kind="empty"
                    icon="key"
                    title="No secrets yet"
                    message={empty}
                    action={add}
                />
            ) : (
                <>
                    {(searching || needsSearch(total)) && <FindBar label="Search secrets" value={list.search} onValueChange={list.setSearch} />}
                    {total === 0 ? (
                        <NothingMatched />
                    ) : (
                        <EntryList aria-label={title} className="mt-0 mb-0">
                            {list.data.items.map((secret) => (
                                <EntryRow
                                    key={secret.name}
                                    mono
                                    name={secret.name}
                                    detail={usedBy(secret.used_by)}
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
                    <p className="pt-16 type-small text-faint">{note}</p>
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
                            const write = await store.set(name, value)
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
                        message={replacingMessage}
                        onCancel={() => setReplacing(null)}
                        onSave={async (name, value) => {
                            await store.set(name, value)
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
                message={deleting?.used_by.length ? 'These stop working until there is a secret of this name again. This cannot be undone.' : `${unused} This cannot be undone.`}
                removes={deleting ? usesOf(deleting.used_by) : undefined}
                confirmLabel="Delete secret"
                busy={deleteBusy}
                error={deleteError}
                onConfirm={() => void confirmDelete()}
                onCancel={cancelDelete}
            />
        </PageFrame>
    )
}
