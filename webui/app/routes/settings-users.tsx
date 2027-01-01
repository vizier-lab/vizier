import { Button, Dialog, EntryList, EntryRow, Notice, Select, Skeleton, SortSelect, TextField } from '@vizier/design'
import { useEffect, useMemo, useState } from 'react'
import { Link } from 'react-router'
import { paged } from '../api/client'
import { createUser, deleteUser, updateUser, type Role, type UserSummary } from '../api/endpoints/auth'
import { longDate } from '../lib/format'
import { usePagedList } from '../lib/usePagedList'
import { ConfirmDialog } from '../screens/shared/ConfirmDialog'
import { DeleteButton, FindBar, NothingMatched, PageEmpty, Pager, needsSearch } from '../screens/shared/Entries'
import { PersonFace, PersonName } from '../screens/shared/PersonFace'
import { PageFrame } from '../screens/shared/PageFrame'
import { useSession } from '../stores/session'
import { toast } from '../stores/toasts'

const SORTS = [
    { value: 'created', label: 'Newest' },
    { value: 'username', label: 'Username' },
]

/** The roles to pick from: the ones most people hold, which is all of them below a hundred. */
function useRoles(): Role[] {
    const [roles, setRoles] = useState<Role[]>([])
    useEffect(() => {
        paged<Role>('/auth/roles', { limit: 100, sort: 'people' }).then((p) => setRoles(p?.items ?? []), () => setRoles([]))
    }, [])
    return roles
}

export default function SettingsUsers() {
    const me = useSession((s) => s.user)
    const canRoles = useSession((s) => s.can)('roles:manage')
    const list = usePagedList<UserSummary>('/auth/users', { sort: 'created' })
    const roles = useRoles()
    const [adding, setAdding] = useState(false)
    const [deleting, setDeleting] = useState<UserSummary | null>(null)

    const roleOptions = (current?: UserSummary) => {
        // The system role belongs to the one person who set up this Vizier: nobody else is offered it.
        const options = roles.filter((r) => !r.is_system).map((r) => ({ value: r.role_id, label: r.name }))
        // A role left out above (the system role, or one beyond the first hundred) stays visible on the person who has it.
        return current && !options.some((o) => o.value === current.role_id) ? [...options, { value: current.role_id, label: current.role_name ?? current.role_id }] : options
    }

    const filters = useMemo(
        () => [
            { value: 'all', label: 'Every role' },
            ...Object.keys(list.data?.counts ?? {})
                .filter((k) => k.startsWith('role:'))
                .map((k) => ({ value: k, label: k.slice(5) })),
        ],
        [list.data?.counts]
    )

    const changeRole = async (user: UserSummary, role_id: string) => {
        try {
            await updateUser(user.user_id, { role_id })
            list.reload()
        } catch (e) {
            toast.error('Couldn’t change the role', e instanceof Error ? e.message : undefined)
        }
    }

    const total = list.data?.total ?? 0
    const searching = list.state.q !== '' || list.search !== '' || list.state.filter !== 'all'

    const row = (user: UserSummary) => {
        const self = user.user_id === me?.user_id
        // Whoever set up this Vizier keeps that role, and can't be deleted.
        const owner = roles.some((r) => r.is_system && r.role_id === user.role_id)
        return (
            <EntryRow
                key={user.user_id}
                lead={<PersonFace person={user} size="xs" aria-hidden />}
                name={
                    <>
                        <PersonName person={user} />
                        {self && <span className="font-normal text-faint"> (you)</span>}
                    </>
                }
                detail={<span className="type-mono-xs">@{user.username}</span>}
                fact={user.role_name ?? roleOptions(user).find((o) => o.value === user.role_id)?.label}
            >
                {owner ? (
                    <p className="type-small text-faint">
                        Joined {longDate(user.created_at)}. The {user.role_name} role belongs to whoever set up this Vizier, so it can’t be changed.
                    </p>
                ) : (
                    <>
                        <Select
                            className="max-w-280"
                            label="Role"
                            helper="Applies on their next request."
                            options={roleOptions(user)}
                            value={user.role_id}
                            onChange={(role) => void changeRole(user, role)}
                        />
                        <p className="type-small text-faint">Joined {longDate(user.created_at)}</p>
                        {!self && (
                            <DeleteButton className="self-start" onClick={() => setDeleting(user)}>
                                Delete {user.username}
                            </DeleteButton>
                        )}
                    </>
                )}
            </EntryRow>
        )
    }

    return (
        <PageFrame
            title="Users"
            width="column"
            actions={
                <Button variant="primary" icon="plus" onClick={() => setAdding(true)}>
                    Add user
                </Button>
            }
        >
            {list.error && !list.data ? (
                <PageEmpty kind="error" title="Couldn’t load the users" message={list.error.message} />
            ) : !list.data ? (
                <Skeleton variant="rows" />
            ) : (
                <>
                    {(searching || needsSearch(total)) && (
                        <FindBar label="Search users" value={list.search} onValueChange={list.setSearch}>
                            <SortSelect label="Role" value={list.state.filter} options={filters} onChange={list.setFilter} />
                            <SortSelect label="Sort" value={list.state.sort || 'created'} options={SORTS} onChange={list.setSort} />
                        </FindBar>
                    )}
                    {total === 0 ? (
                        <NothingMatched message="Try another word or role." />
                    ) : (
                        <EntryList aria-label="Users" className="mt-0 mb-0">
                            {list.data.items.map(row)}
                        </EntryList>
                    )}
                    <Pager page={list.state.page} total={total} onPage={list.setPage} />
                    <p className="pt-16 type-small text-faint">
                        Everyone who can sign in to this Vizier. Their{' '}
                        {canRoles ? (
                            <Link className="text-fg underline underline-offset-2" to="/settings/roles">
                                role
                            </Link>
                        ) : (
                            'role'
                        )}{' '}
                        decides what they can do.
                    </p>
                </>
            )}

            <Dialog open={adding} title="Add user" confirmLabel="" onConfirm={() => {}} onCancel={() => setAdding(false)}>
                {adding && (
                    <AddUser
                        roles={roleOptions()}
                        onCancel={() => setAdding(false)}
                        onAdded={() => {
                            setAdding(false)
                            list.reload()
                            toast.success('User added')
                        }}
                    />
                )}
            </Dialog>

            <ConfirmDialog
                open={deleting !== null}
                title={`Delete ${deleting?.username ?? 'user'}?`}
                message="They can no longer sign in. Agents they own stay."
                confirmLabel="Delete user"
                onConfirm={async () => {
                    const user = deleting
                    setDeleting(null)
                    if (!user) return
                    try {
                        await deleteUser(user.user_id)
                        list.reload()
                    } catch (e) {
                        toast.error('Couldn’t delete the user', e instanceof Error ? e.message : undefined)
                    }
                }}
                onCancel={() => setDeleting(null)}
            />
        </PageFrame>
    )
}

function AddUser({ roles, onCancel, onAdded }: { roles: { value: string; label: string }[]; onCancel: () => void; onAdded: () => void }) {
    const [username, setUsername] = useState('')
    const [password, setPassword] = useState('')
    const [role, setRole] = useState('')
    const [busy, setBusy] = useState(false)
    const [error, setError] = useState<string>()
    const short = password !== '' && password.length < 8
    return (
        <form
            className="flex flex-col gap-16"
            onSubmit={async (e) => {
                e.preventDefault()
                setBusy(true)
                setError(undefined)
                try {
                    await createUser(username.trim(), password, role || undefined)
                    onAdded()
                } catch (err) {
                    setError(err instanceof Error ? err.message : 'The user could not be added.')
                } finally {
                    setBusy(false)
                }
            }}
        >
            {error && <Notice tone="failed" title="The user wasn’t added">{error}</Notice>}
            <TextField label="Username" value={username} autoComplete="off" autoFocus onChange={(e) => setUsername(e.target.value)} />
            <TextField label="Password" type="password" autoComplete="new-password" value={password} invalid={short} helper="At least 8 characters." onChange={(e) => setPassword(e.target.value)} />
            <Select label="Role" options={roles} value={role || undefined} placeholder="Choose a role" onChange={setRole} />
            <div className="flex justify-end gap-8">
                <Button type="button" onClick={onCancel}>Cancel</Button>
                <Button type="submit" variant="primary" loading={busy} disabled={!username.trim() || password.length < 8}>Add user</Button>
            </div>
        </form>
    )
}
