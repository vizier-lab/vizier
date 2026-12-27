import { Button, Dialog, EntryList, EntryRow, Skeleton, SortSelect } from '@vizier/design'
import { useState } from 'react'
import { useNavigate } from 'react-router'
import { createRole, type Role } from '../api/endpoints/auth'
import { peopleCount, permissionCount } from '../lib/permissions'
import { usePagedList } from '../lib/usePagedList'
import { RoleNameForm } from '../screens/settings/RoleNameForm'
import { FindBar, NothingMatched, PageEmpty, Pager, needsSearch, useGo } from '../screens/shared/Entries'
import { PageFrame } from '../screens/shared/PageFrame'

const SORTS = [
    { value: 'people', label: 'People' },
    { value: 'name', label: 'Name' },
]

/** Every role. One opens on its own page, where its permissions are. */
export default function SettingsRoles() {
    const navigate = useNavigate()
    const list = usePagedList<Role>('/auth/roles', { sort: 'people' })
    const [naming, setNaming] = useState(false)
    const go = useGo()
    const total = list.data?.total ?? 0
    const searching = list.state.q !== '' || list.search !== ''
    const hrefOf = (id: string) => `/settings/roles/${encodeURIComponent(id)}`

    return (
        <PageFrame
            title="Roles"
            width="column"
            actions={
                <Button variant="primary" icon="plus" onClick={() => setNaming(true)}>
                    New role
                </Button>
            }
        >
            {list.error && !list.data ? (
                <PageEmpty kind="error" title="Couldn’t load the roles" message={list.error.message} />
            ) : !list.data ? (
                <Skeleton variant="rows" />
            ) : (
                <>
                    {(searching || needsSearch(total)) && (
                        <FindBar label="Search roles" value={list.search} onValueChange={list.setSearch}>
                            <SortSelect label="Sort" value={list.state.sort || 'people'} options={SORTS} onChange={list.setSort} />
                        </FindBar>
                    )}
                    {total === 0 ? (
                        <NothingMatched />
                    ) : (
                        <EntryList aria-label="Roles" className="mt-0 mb-0">
                            {list.data.items.map((role) => (
                                <EntryRow
                                    key={role.role_id}
                                    name={role.name}
                                    detail={role.is_system ? 'Built in · all permissions' : permissionCount(role.permissions.length)}
                                    fact={peopleCount(role.people)}
                                    {...go(hrefOf(role.role_id))}
                                />
                            ))}
                        </EntryList>
                    )}
                    <Pager page={list.state.page} total={total} onPage={list.setPage} />
                    <p className="pt-16 type-small text-faint">
                        A role says what someone may do across the whole install. What they may do on one agent comes from owning it or from how it’s shared with them.
                    </p>
                </>
            )}

            <Dialog open={naming} title="New role" confirmLabel="" onConfirm={() => {}} onCancel={() => setNaming(false)}>
                {naming && (
                    <RoleNameForm
                        initial=""
                        onCancel={() => setNaming(false)}
                        onCreate={async (name) => {
                            const made = await createRole(name, [])
                            setNaming(false)
                            navigate(hrefOf(made.role_id))
                        }}
                    />
                )}
            </Dialog>
        </PageFrame>
    )
}
