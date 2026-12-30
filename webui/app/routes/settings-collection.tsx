import { CollectionModelEditor, EntryList, EntryRow, ProviderLogo, Skeleton, TextField } from '@vizier/design'
import { useEffect, useState } from 'react'
import { useNavigate, useParams } from 'react-router'
import { ApiError } from '../api/client'
import { createCollection, deleteCollection, getCollection, updateCollection, type CollectionDetail, type CollectionModel, type RealModel } from '../api/endpoints/collections'
import type { AffectedAgent } from '../api/endpoints/providers'
import { PERMISSIONS, useCan } from '../lib/access'
import { invalidateCatalogue, logoOf } from '../lib/catalogue'
import { collectionModels, collectionProblem, ruleNote, stepsNote, type Known } from '../lib/collections'
import { RealModelPicker, useRealModels } from '../screens/providers/RealModelPicker'
import { ConfirmDialog } from '../screens/shared/ConfirmDialog'
import { DeleteSection, FormBar, PageEmpty, Section, Sections, useGo } from '../screens/shared/Entries'
import { PageFrame } from '../screens/shared/PageFrame'
import { toast } from '../stores/toasts'

const NEW_ID = 'new'
const back = { href: '/settings/providers', label: 'Providers' }
const blank: CollectionModel = { id: '', name: '', kind: 'chat', steps: [], rules: [], reader: null }
const same = (a: RealModel, b: RealModel) => a.provider === b.provider && a.model === b.model
const agentsWord = (n: number) => (n === 1 ? '1 agent' : `${n} agents`)

/** One collection: its models with their rules and fallbacks, who can use it, and deletion. */
export default function SettingsCollection() {
    const { collectionId = '' } = useParams()
    // Keyed, so a collection that was just made opens as itself and not over the form that made it.
    return <CollectionPage key={collectionId} id={collectionId} />
}

function CollectionPage({ id }: { id: string }) {
    const navigate = useNavigate()
    const go = useGo()
    const canSeeRoles = useCan(PERMISSIONS.roles)
    const isNew = id === NEW_ID
    const [collection, setCollection] = useState<CollectionDetail | null>(null)
    const [failed, setFailed] = useState<'missing' | 'error'>()
    const [name, setName] = useState('')
    const [models, setModels] = useState<CollectionModel[]>(isNew ? [blank] : [])
    const [saving, setSaving] = useState(false)
    const [deleting, setDeleting] = useState(false)
    /** Agents that use a model this save takes away. */
    const [losing, setLosing] = useState<AffectedAgent[]>()
    const chat = useRealModels('chat')
    const image = useRealModels('image')

    const show = (c: CollectionDetail) => {
        setCollection(c)
        setName(c.name)
        setModels(c.models)
    }
    useEffect(() => {
        if (isNew) return
        let live = true
        getCollection(id).then(
            (c) => live && show(c),
            (e) => live && setFailed(e instanceof ApiError && e.status === 404 ? 'missing' : 'error')
        )
        return () => {
            live = false
        }
    }, [id, isNew])

    if (failed)
        return (
            <PageFrame title="Collection" width="column" back={back}>
                <PageEmpty
                    kind="error"
                    title={failed === 'missing' ? 'This collection isn’t there' : 'Couldn’t load the collection'}
                    message={failed === 'missing' ? 'It may have been deleted. Every collection is listed on Providers.' : 'Reload the page to try again.'}
                />
            </PageFrame>
        )
    if (!isNew && !collection)
        return (
            <PageFrame title="Collection" width="column" back={back}>
                <Skeleton variant="sections" />
            </PageFrame>
        )

    const agents = collection?.used_by ?? []
    const dirty = isNew || name !== collection?.name || JSON.stringify(models) !== JSON.stringify(collection?.models)
    const problem = collectionProblem(name, models)

    const listsOf = (real: RealModel) => [...chat.choices, ...image.choices].find((c) => same(c, real))
    const providerOf = (real: RealModel) => [...chat.providers, ...image.providers].find((p) => p.id === real.provider)
    const knownIn =
        (kind: CollectionModel['kind']): Known =>
        (real) => {
            const hit = listsOf(real)
            // The server checks against the chat models, so a picture model is judged by its provider.
            const missing = kind === 'image' ? !image.loading && !image.failed && !image.providers.some((p) => p.id === real.provider) : !hit && !!collection?.unavailable.some((u) => same(u, real))
            return { name: hit?.name ?? real.model, info: hit?.info, connected: !missing }
        }

    const save = async (confirm = false) => {
        setSaving(true)
        try {
            const body = { name: name.trim(), models: collectionModels(models) }
            const saved = collection ? await updateCollection(collection.id, body, confirm) : await createCollection(body)
            // Collections are listed among the providers wherever a model is chosen.
            invalidateCatalogue()
            setLosing(undefined)
            toast.success(collection ? 'Collection saved' : 'Collection created')
            if (collection) show(saved)
            else navigate(`/settings/collections/${encodeURIComponent(saved.id)}`, { replace: true })
        } catch (e) {
            const affected = e instanceof ApiError && e.status === 409 ? (e.data as { agents?: AffectedAgent[] } | undefined)?.agents : undefined
            if (affected?.length) setLosing(affected)
            else {
                setLosing(undefined)
                toast.error(collection ? 'Couldn’t save the collection' : 'Couldn’t create the collection', e instanceof Error ? e.message : undefined)
            }
        } finally {
            setSaving(false)
        }
    }

    const remove = async () => {
        setDeleting(false)
        if (!collection) return
        try {
            // The dialog has just named the agents, so this is the confirmation.
            await deleteCollection(collection.id, agents.length > 0)
            invalidateCatalogue()
            toast.success(`${collection.name} deleted`)
            navigate(back.href)
        } catch (e) {
            toast.error('Couldn’t delete the collection', e instanceof Error ? e.message : undefined)
        }
    }

    return (
        <PageFrame title={collection?.name ?? 'New collection'} width="column" back={back}>
            <Sections>
                <Section title="Name">
                    <TextField aria-label="Collection name" value={name} maxLength={64} placeholder="Team models" autoFocus={isNew} onChange={(e) => setName(e.target.value)} />
                </Section>
                <Section title="Models" description="People and agents see these names. Each one is a model, with rules and fallbacks if you like.">
                    <CollectionModelEditor
                        models={models}
                        // The editor only offers the conditions the API has.
                        onChange={(next) => setModels(next as CollectionModel[])}
                        defaultOpen={isNew ? 0 : undefined}
                        renderPicker={(slot) => <RealModelPicker slot={slot} models={slot.kind === 'image' ? image : chat} />}
                        describe={(real) => {
                            const from = providerOf(real)
                            return { name: listsOf(real)?.name ?? real.model, logo: <ProviderLogo provider={real.provider} name={from?.name ?? real.provider} size="sm" {...logoOf(from)} /> }
                        }}
                        noteOf={(model) => stepsNote(model as CollectionModel, knownIn(model.kind))}
                        ruleNoteOf={(model, at) => ruleNote(model as CollectionModel, at, knownIn(model.kind))}
                    />
                </Section>
                <Section title="How it chooses" description="The same for every model here.">
                    <div className="flex max-w-[65ch] flex-col gap-10 type-ui-para text-muted">
                        <p>The model is chosen once for each message and stays until the reply is finished. With a rule about the message, a follow-up like “ok, go on” keeps the model of the message before it.</p>
                        <p>If that model is down, over its limit, or its key stops working, the usual model and its fallbacks are tried in order. The one that failed is left alone for 5 minutes.</p>
                        <p>A model that can’t take what was sent is skipped. If a rule chose it, the next rule is checked.</p>
                    </div>
                </Section>
                {collection && (
                    <>
                        <Section title="Who can use it" description="The roles that allow it.">
                            {collection.roles.length === 0 ? (
                                <p className="type-ui text-muted">No role allows it yet.</p>
                            ) : (
                                <EntryList aria-label="Roles">
                                    {collection.roles.map((role) => (
                                        <EntryRow key={role.role_id} name={role.name} {...(canSeeRoles && go(`/settings/roles/${encodeURIComponent(role.role_id)}`))} />
                                    ))}
                                </EntryList>
                            )}
                        </Section>
                        <DeleteSection what={agents.length > 0 ? `${agentsWord(agents.length)} would need another model.` : 'No agent uses it.'} onClick={() => setDeleting(true)}>
                            Delete {collection.name}
                        </DeleteSection>
                    </>
                )}
            </Sections>

            {dirty && (
                <FormBar
                    message={problem ?? (agents.length > 0 ? `Applies to the ${agentsWord(agents.length)} using it, from the next message.` : 'No agent uses it yet.')}
                    disabled={!!problem}
                    saving={saving}
                    saveLabel={isNew ? 'Create collection' : 'Save'}
                    discardLabel={isNew ? 'Cancel' : 'Discard'}
                    onSave={() => void save()}
                    onDiscard={() => (collection ? show(collection) : navigate(back.href))}
                />
            )}

            <ConfirmDialog
                open={deleting}
                title={`Delete ${collection?.name ?? 'collection'}?`}
                message={agents.length > 0 ? 'These agents use it, and that work stops until you choose another model for them:' : 'No agent uses it.'}
                removes={agents.map((a) => a.name)}
                confirmLabel="Delete collection"
                onConfirm={() => void remove()}
                onCancel={() => setDeleting(false)}
            />
            <ConfirmDialog
                open={!!losing}
                title="Save without a model in use?"
                message="These agents use a model you removed, and that work stops until you choose another for them:"
                removes={losing?.map((a) => a.name)}
                confirmLabel="Save without it"
                onConfirm={() => void save(true)}
                onCancel={() => setLosing(undefined)}
            />
        </PageFrame>
    )
}
