import { Button, Dialog, EntryList, EntryRow, MenuItem, MoreMenu, Notice, SecretReveal, Select, Skeleton, SortSelect, TextField } from '@vizier/design'
import { useSearchParams } from 'react-router'
import { useEffect, useState } from 'react'
import { createApiKey, deleteApiKey, type ApiKey } from '../api/endpoints/auth'
import { longDate, relativeTime } from '../lib/format'
import { usePagedList } from '../lib/usePagedList'
import { ConfirmDialog } from '../screens/shared/ConfirmDialog'
import { FindBar, NothingMatched, PageEmpty, Pager, needsSearch } from '../screens/shared/Entries'
import { PageFrame } from '../screens/shared/PageFrame'
import { toast } from '../stores/toasts'

const SORTS = [
    { value: 'created', label: 'Newest' },
    { value: 'last_used', label: 'Last used' },
]

const EXPIRY = [
    { value: 'never', label: 'Never expires' },
    { value: '30', label: '30 days' },
    { value: '90', label: '90 days' },
    { value: '365', label: '1 year' },
]

const expired = (key: ApiKey) => !!key.expires_at && new Date(key.expires_at).getTime() <= Date.now()

export default function SettingsApiKeys() {
    const list = usePagedList<ApiKey>('/auth/api-keys', { sort: 'created' })
    const [creating, setCreating] = useState(false)
    // `?new=1` is the search's "Create API key".
    const [params, setParams] = useSearchParams()
    const asked = params.get('new') === '1'
    useEffect(() => {
        if (!asked) return
        setCreating(true)
        setParams({}, { replace: true })
    }, [asked, setParams])
    const [revealed, setRevealed] = useState<{ name: string; key: string }>()
    const [deleting, setDeleting] = useState<ApiKey | null>(null)

    const total = list.data?.total ?? 0
    const searching = list.state.q !== '' || list.search !== ''
    const add = (
        <Button variant="primary" icon="plus" onClick={() => setCreating(true)}>
            New key
        </Button>
    )

    return (
        <PageFrame title="API keys" width="column" actions={(total > 0 || searching) && add}>
            {revealed && (
                <SecretReveal
                    className="mb-24"
                    title={`Key “${revealed.name}” created. Copy it now: it won’t be shown again.`}
                    secret={revealed.key}
                    onDismiss={() => setRevealed(undefined)}
                />
            )}
            {list.error && !list.data ? (
                <PageEmpty kind="error" title="Couldn’t load your keys" message={list.error.message} />
            ) : !list.data ? (
                <Skeleton variant="rows" />
            ) : total === 0 && !searching ? (
                <PageEmpty kind="empty" icon="key" title="No API keys" message="Make a key to call the Vizier API from a script." action={add} />
            ) : (
                <>
                    {(searching || needsSearch(total)) && (
                        <FindBar label="Search keys" value={list.search} onValueChange={list.setSearch}>
                            <SortSelect label="Sort" value={list.state.sort || 'created'} options={SORTS} onChange={list.setSort} />
                        </FindBar>
                    )}
                    {total === 0 ? (
                        <NothingMatched />
                    ) : (
                        <EntryList aria-label="API keys" className="mt-0 mb-0">
                            {list.data.items.map((key) => (
                                <EntryRow
                                    key={key.id}
                                    name={key.name}
                                    detail={
                                        <>
                                            {key.prefix && <span className="type-mono-xs">{key.prefix}…</span>}
                                            {key.expires_at && `${key.prefix ? ' · ' : ''}${expired(key) ? 'expired' : 'expires'} ${longDate(key.expires_at)}`}
                                        </>
                                    }
                                    fact={key.last_used_at ? `Used ${relativeTime(key.last_used_at)}` : 'Never used'}
                                    off={expired(key)}
                                    action={
                                        <MoreMenu label={`More for ${key.name}`} size="sm">
                                            <MenuItem label="Delete" tone="danger" onClick={() => setDeleting(key)} />
                                        </MoreMenu>
                                    }
                                />
                            ))}
                        </EntryList>
                    )}
                    <Pager page={list.state.page} total={total} onPage={list.setPage} />
                    <p className="pt-16 type-small text-faint">A key lets a script use Vizier as you. It is shown once, when it is made.</p>
                </>
            )}

            <Dialog open={creating} title="New API key" confirmLabel="" onConfirm={() => {}} onCancel={() => setCreating(false)}>
                {creating && (
                    <NewKeyForm
                        onCancel={() => setCreating(false)}
                        onCreated={(name, key) => {
                            setCreating(false)
                            setRevealed({ name, key })
                            list.reload()
                        }}
                    />
                )}
            </Dialog>

            <ConfirmDialog
                open={deleting !== null}
                title={`Delete ${deleting?.name ?? 'key'}?`}
                message="Anything using this key stops working at once."
                confirmLabel="Delete key"
                onConfirm={async () => {
                    const key = deleting
                    setDeleting(null)
                    if (!key) return
                    try {
                        await deleteApiKey(key.id)
                        list.reload()
                        toast.success('Key deleted')
                    } catch (e) {
                        toast.error('Couldn’t delete the key', e instanceof Error ? e.message : undefined)
                    }
                }}
                onCancel={() => setDeleting(null)}
            />
        </PageFrame>
    )
}

function NewKeyForm({ onCancel, onCreated }: { onCancel: () => void; onCreated: (name: string, key: string) => void }) {
    const [name, setName] = useState('')
    const [expiry, setExpiry] = useState('never')
    const [busy, setBusy] = useState(false)
    const [error, setError] = useState<string>()
    return (
        <form
            className="flex flex-col gap-16"
            onSubmit={async (e) => {
                e.preventDefault()
                setBusy(true)
                setError(undefined)
                try {
                    const made = await createApiKey(name.trim(), expiry === 'never' ? undefined : Number(expiry))
                    onCreated(made.name, made.key)
                } catch (err) {
                    setError(err instanceof Error ? err.message : 'The key could not be made.')
                } finally {
                    setBusy(false)
                }
            }}
        >
            {error && <Notice tone="failed" title="The key wasn’t made">{error}</Notice>}
            <TextField label="Name" value={name} placeholder="home-assistant" helper="What the key is for." autoFocus onChange={(e) => setName(e.target.value)} />
            <Select label="Expires" options={EXPIRY} value={expiry} onChange={setExpiry} />
            <div className="flex justify-end gap-8">
                <Button type="button" onClick={onCancel}>Cancel</Button>
                <Button type="submit" variant="primary" loading={busy} disabled={!name.trim()}>Create key</Button>
            </div>
        </form>
    )
}
