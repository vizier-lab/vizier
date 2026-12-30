import { Button, CollectionMark, Dialog, EntryList, EntryRow, FilterTabs, ProviderLogo, Skeleton, Switch } from '@vizier/design'
import { useEffect, useMemo, useState, type ReactNode } from 'react'
import { useNavigate, useParams } from 'react-router'
import { ApiError } from '../api/client'
import { availablePermissions, createRole, deleteRole, getRole, modelCheck, updateRole, type Role, type RoleModelCheckAgent } from '../api/endpoints/auth'
import { allProviders, type ProviderSummary } from '../api/endpoints/catalogue'
import { listCollections, type Collection } from '../api/endpoints/collections'
import { logoOf } from '../lib/catalogue'
import { collectionSummary } from '../lib/collections'
import { isConnected } from '../lib/mediaProviders'
import { groupsFor } from '../lib/permissions'
import { RoleNameForm } from '../screens/settings/RoleNameForm'
import { ConfirmDialog } from '../screens/shared/ConfirmDialog'
import { DeleteSection, FormBar, Group, PageEmpty, Section, Sections, useGo } from '../screens/shared/Entries'
import { PageFrame } from '../screens/shared/PageFrame'
import { toast } from '../stores/toasts'

/** The kinds of work the server names, as a row says them. */
const WORK: Record<string, string> = {
    chat: 'Chat',
    learning: 'Learning',
    scheduled: 'Scheduled tasks',
    triggers: 'Triggers',
    read_image: 'Reading images',
    triage: 'Sorting events',
    image_gen: 'Drawing',
}

function ModelGroup({ label, children }: { label: string; children: ReactNode }) {
    return (
        <div className="mt-8 flex min-w-0 flex-col gap-14">
            <h3 className="type-label text-faint">{label}</h3>
            {children}
        </div>
    )
}

/** One role on its own page: who holds it and what it grants. */
export default function SettingsRole() {
    const { roleId = '' } = useParams()
    const navigate = useNavigate()
    const go = useGo()
    const [role, setRole] = useState<Role | null>(null)
    const [missing, setMissing] = useState(false)
    const [available, setAvailable] = useState<string[]>([])
    const [granted, setGranted] = useState<Set<string>>(new Set())
    const [everyModel, setEveryModel] = useState(true)
    const [allowed, setAllowed] = useState<Set<string>>(new Set())
    const [providers, setProviders] = useState<ProviderSummary[]>([])
    const [collections, setCollections] = useState<Collection[]>([])
    const [stopping, setStopping] = useState<RoleModelCheckAgent[]>([])
    const [busy, setBusy] = useState(false)
    const [naming, setNaming] = useState(false)
    const [deleting, setDeleting] = useState(false)

    useEffect(() => {
        availablePermissions().then(setAvailable, () => setAvailable([]))
    }, [])
    useEffect(() => {
        allProviders().then((all) => setProviders((all ?? []).filter((p) => p.origin !== 'collection')), () => {})
        listCollections().then((all) => setCollections(all ?? []), () => {})
    }, [])
    useEffect(() => {
        setRole(null)
        setStopping([])
        getRole(roleId).then(
            (r) => {
                setRole(r)
                setGranted(new Set(r.permissions))
                setEveryModel(r.models == null)
                setAllowed(new Set(r.models ?? []))
            },
            (e) => {
                if (e instanceof ApiError && e.status === 404) setMissing(true)
                else toast.error('Couldn’t load the role', e instanceof Error ? e.message : undefined)
            }
        )
    }, [roleId])

    const groups = useMemo(() => groupsFor(available), [available])
    useEffect(() => {
        if (!role || role.is_system || everyModel) {
            setStopping([])
            return
        }
        let live = true
        modelCheck(role.role_id, [...allowed]).then((r) => live && setStopping(r.agents), () => live && setStopping([]))
        return () => { live = false }
    }, [role, everyModel, allowed])

    const back = { href: '/settings/roles', label: 'Roles' }
    if (missing) {
        return (
            <PageFrame title="Role" width="column" back={back}>
                <PageEmpty kind="error" title="This role isn’t there" message="It may have been deleted. Every role is listed on Roles." />
            </PageFrame>
        )
    }

    const builtIn = !!role?.is_system
    const wasEvery = role?.models == null
    const modelsDirty = !!role && !builtIn && (everyModel !== wasEvery || (!everyModel && (allowed.size !== (role.models?.length ?? 0) || (role.models ?? []).some((m) => !allowed.has(m)))))
    const dirty = !!role && !builtIn && (granted.size !== role.permissions.length || role.permissions.some((p) => !granted.has(p)) || modelsDirty)
    const toggleModel = (id: string, on: boolean) =>
        setAllowed((list) => {
            const next = new Set(list)
            if (on) next.add(id)
            else next.delete(id)
            return next
        })
    // The catalogue has dozens nobody connected; one the saved limit already names stays, so it can be taken off.
    const offered = providers.filter((p) => isConnected(p) || p.origin === 'custom' || role?.models?.includes(p.id))
    const limitRow = (id: string, name: string, lead: ReactNode, detail: string) => (
        <EntryRow
            key={id}
            lead={lead}
            name={name}
            detail={detail}
            off={!allowed.has(id)}
            action={<Switch aria-label={name} checked={allowed.has(id)} onCheckedChange={(on) => toggleModel(id, on)} />}
        />
    )
    const willStop = new Set(stopping.filter((a) => a.state === 'will_stop').map((a) => a.id)).size
    const toggle = (permission: string, on: boolean) =>
        setGranted((g) => {
            const next = new Set(g)
            if (on) next.add(permission)
            else next.delete(permission)
            return next
        })

    const save = async () => {
        if (!role) return
        setBusy(true)
        try {
            await updateRole(role.role_id, role.name, [...granted], everyModel ? null : [...allowed])
            toast.success('Role saved')
            setRole({ ...role, permissions: [...granted], models: everyModel ? null : [...allowed] })
        } catch (e) {
            toast.error('Couldn’t save the role', e instanceof Error ? e.message : undefined)
        } finally {
            setBusy(false)
        }
    }

    return (
        <PageFrame width="column" back={back} title={role?.name ?? 'Role'} actions={role && <Button onClick={() => setNaming(true)}>Duplicate</Button>}>
            {!role ? (
                <Skeleton variant="sections" />
            ) : (
                <>
                    <Sections>
                        <Section title="People">
                            {role.people === 0 ? (
                                <p className="type-ui text-muted">No one holds this role.</p>
                            ) : (
                                <EntryList aria-label="People">
                                    <EntryRow
                                        name={role.people === 1 ? '1 person holds this role' : `${role.people} people hold this role`}
                                        fact="See them"
                                        {...go(`/settings/users?filter=${encodeURIComponent(`role:${role.name}`)}`)}
                                    />
                                </EntryList>
                            )}
                        </Section>
                        <Section title="Models" description="What these people can choose for their agents and chats, drawing included.">
                            {builtIn ? (
                                <p className="type-ui text-fg">Every provider and collection, including ones added later.</p>
                            ) : (
                                <>
                                    <FilterTabs
                                        aria-label="Which models"
                                        className="self-start"
                                        options={[
                                            { value: 'every', label: 'Every provider' },
                                            { value: 'only', label: 'Only these' },
                                        ]}
                                        value={everyModel ? 'every' : 'only'}
                                        onChange={(v) => setEveryModel(v === 'every')}
                                    />
                                    {everyModel ? (
                                        <p className="type-small text-faint">Including providers and collections added later.</p>
                                    ) : (
                                        <>
                                            {collections.length > 0 && (
                                                <ModelGroup label="Collections">
                                                    <Group label="Collections" items={collections} render={(c) => limitRow(c.id, c.name, <CollectionMark name={c.name} />, collectionSummary(c))} />
                                                </ModelGroup>
                                            )}
                                            {offered.length > 0 && (
                                                <ModelGroup label="Providers">
                                                    <Group label="Providers" items={offered} render={(p) => limitRow(p.id, p.name, <ProviderLogo provider={p.id} name={p.name} size="sm" {...logoOf(p)} />, isConnected(p) || p.origin === 'custom' ? 'All its models' : 'Not connected')} />
                                                </ModelGroup>
                                            )}
                                            <p className={allowed.size > 0 ? 'type-small text-faint' : 'type-small text-retrying'}>
                                                {allowed.size > 0 ? 'A collection gives its own models only, not the rest of the provider they come from.' : 'With nothing on, these people can’t choose a model for a new agent.'}
                                            </p>
                                            {stopping.length > 0 && (
                                                <ModelGroup label="Agents on other models">
                                                    <Group
                                                        label="Agents on other models"
                                                        items={stopping}
                                                        render={(a) => (
                                                            <EntryRow
                                                                key={`${a.id}/${a.model}`}
                                                                name={a.name}
                                                                detail={`${a.model} · ${a.work.map((w) => WORK[w] ?? w).join(', ')}`}
                                                                fact={a.state === 'stopped' ? 'Stopped' : 'Will stop'}
                                                                tone="waiting"
                                                            />
                                                        )}
                                                    />
                                                    <p className="type-small text-faint">They stop until their model is changed or allowed again. A reply being written is finished first.</p>
                                                </ModelGroup>
                                            )}
                                        </>
                                    )}
                                </>
                            )}
                        </Section>
                        {builtIn ? (
                            <Section title="Permissions" description="Built in, so it can’t be edited.">
                                <p className="type-ui text-fg">All of them, on every agent.</p>
                                <p className="-mt-8 type-small text-faint">Duplicate it to make a custom role with the same permissions.</p>
                            </Section>
                        ) : (
                            groups.map((g) => (
                                <Section key={g.title} title={g.title} description={g.description}>
                                    <EntryList aria-label={g.title}>
                                        {g.items.map((i) => (
                                            <EntryRow
                                                key={i.permission}
                                                name={i.label}
                                                detail={i.detail}
                                                action={<Switch aria-label={i.label} checked={granted.has(i.permission)} onCheckedChange={(on) => toggle(i.permission, on)} />}
                                            />
                                        ))}
                                    </EntryList>
                                </Section>
                            ))
                        )}
                        {!builtIn && <DeleteSection what={role.people > 0 ? 'Move the people who hold it to another role first.' : 'No one holds it.'} onClick={() => setDeleting(true)}>Delete {role.name}</DeleteSection>}
                    </Sections>
                    {dirty && (
                        <FormBar
                            message={willStop > 0 ? `${willStop === 1 ? '1 agent' : `${willStop} agents`} will stop. The rest applies on the next request.` : 'Applies to everyone who holds it, on their next request.'}
                            discardLabel="Discard"
                            saving={busy}
                            onSave={() => void save()}
                            onDiscard={() => {
                                setGranted(new Set(role.permissions))
                                setEveryModel(role.models == null)
                                setAllowed(new Set(role.models ?? []))
                            }}
                        />
                    )}
                </>
            )}

            <Dialog open={naming} title={`Duplicate ${role?.name ?? 'role'}`} confirmLabel="" onConfirm={() => {}} onCancel={() => setNaming(false)}>
                {naming && role && (
                    <RoleNameForm
                        initial={`${role.name}-copy`}
                        onCancel={() => setNaming(false)}
                        onCreate={async (name) => {
                            const made = await createRole(name, role.is_system ? available : [...granted], role.models ?? null)
                            setNaming(false)
                            navigate(`/settings/roles/${encodeURIComponent(made.role_id)}`)
                        }}
                    />
                )}
            </Dialog>

            <ConfirmDialog
                open={deleting}
                title={`Delete ${role?.name ?? 'role'}?`}
                message={role && role.people > 0 ? `${role.people} ${role.people === 1 ? 'person holds' : 'people hold'} this role. Move them to another role first; a role someone holds can’t be deleted.` : 'No one holds it.'}
                confirmLabel="Delete role"
                onConfirm={async () => {
                    setDeleting(false)
                    if (!role) return
                    try {
                        await deleteRole(role.role_id)
                        navigate('/settings/roles')
                    } catch (e) {
                        toast.error('Couldn’t delete the role', e instanceof Error ? e.message : undefined)
                    }
                }}
                onCancel={() => setDeleting(false)}
            />
        </PageFrame>
    )
}
