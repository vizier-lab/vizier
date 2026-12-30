import { Button, CollectionMark, CollectionModelEditor, Dialog, EntryList, EntryRow, Skeleton, type EditorChoice, type EditorModel } from '@vizier/design'
import { useEffect, useState } from 'react'
import { useNavigate, useParams } from 'react-router'
import { createCollection, getCollection, updateCollection, deleteCollection, type CollectionModel, type CollectionDetail } from '../api/endpoints/collections'
import { Section, Sections } from '../screens/shared/Entries'
import { PageFrame } from '../screens/shared/PageFrame'
import { ModelSelect } from '../screens/agents/ModelSelect'
import { toast } from '../stores/toasts'

const NEW_ID = 'new'

function freshCollection(): CollectionDetail {
    return {
        id: NEW_ID,
        name: 'New collection',
        models: [],
        agents: 0,
        providers: 0,
        used_by: [],
        roles: [],
        unavailable: [],
        created_at: '',
        updated_at: '',
    }
}

/** One collection: its models, rules, roles and deletion. */
export default function SettingsCollection() {
    const { collectionId = '' } = useParams()
    const navigate = useNavigate()
    const isNew = collectionId === NEW_ID
    const [collection, setCollection] = useState<CollectionDetail | null>(isNew ? freshCollection() : null)
    const [name, setName] = useState(isNew ? 'New collection' : '')
    const [models, setModels] = useState<CollectionModel[]>([])
    const [saving, setSaving] = useState(false)
    const [deleting, setDeleting] = useState(false)

    useEffect(() => {
        if (isNew) return
        getCollection(collectionId).then(
            (c) => { setCollection(c); setName(c.name); setModels(c.models) },
            () => toast.error('Couldn’t load the collection')
        )
    }, [collectionId, isNew])

    if (!collection) return <PageFrame title="Collection" width="column" back={{ href: '/settings/providers', label: 'Providers' }}><Skeleton variant="sections" /></PageFrame>
    const busy = collection.used_by.length > 0
    const originalName = isNew ? 'New collection' : collection.name
    const originalModels = isNew ? [] : collection.models
    const dirty = name !== originalName || JSON.stringify(models) !== JSON.stringify(originalModels)

    const save = async () => {
        setSaving(true)
        try {
            const body = { name, models }
            if (isNew) {
                const created = await createCollection(body)
                setCollection(created); setName(created.name); setModels(created.models)
                toast.success('Collection created')
                navigate(`/settings/collections/${encodeURIComponent(created.id)}`, { replace: true })
            } else {
                const saved = await updateCollection(collection.id, body)
                setCollection(saved); setName(saved.name); setModels(saved.models)
                toast.success('Collection saved')
            }
        } catch (e) { toast.error(isNew ? 'Couldn’t create the collection' : 'Couldn’t save the collection', e instanceof Error ? e.message : undefined) }
        finally { setSaving(false) }
    }

    const renderPicker = (value: EditorChoice, onChange: (next: EditorChoice) => void, kind: 'chat' | 'image') =>
        kind === 'chat' ? (
            <ModelSelect compact provider={value.provider} model={value.model} onChange={(c) => onChange({ provider: c.provider, model: c.model })} />
        ) : (
            <div className="grid grid-cols-1 gap-8 sm:grid-cols-2">
                <input
                    aria-label="Image provider"
                    className="h-40 rounded-md border border-border well px-12 type-body"
                    placeholder="Provider, e.g. hyperbolic"
                    value={value.provider}
                    onChange={(e) => onChange({ ...value, provider: e.target.value })}
                />
                <input
                    aria-label="Image model"
                    className="h-40 rounded-md border border-border well px-12 type-body"
                    placeholder="Model id"
                    value={value.model}
                    onChange={(e) => onChange({ ...value, model: e.target.value })}
                />
            </div>
        )

    return (
        <PageFrame title={collection.name || 'New collection'} width="column" back={{ href: '/settings/providers', label: 'Providers' }}>
            <Sections>
                <Section title="Name">
                    <input aria-label="Collection name" className="h-40 w-full rounded-md border border-border well px-12 type-body" value={name} onChange={(e) => setName(e.target.value)} />
                </Section>
                <Section title="Models" description="The usual model, its fallbacks, rules and reader.">
                    <CollectionModelEditor
                        models={models as unknown as EditorModel[]}
                        onChange={(next) => setModels(next as unknown as CollectionModel[])}
                        onRemoveModel={(index) => setModels(models.filter((_, i) => i !== index))}
                        renderModelPicker={renderPicker}
                        warnings={collection.unavailable.map((r) => `${r.provider}/${r.model} is skipped: not connected here.`)}
                    />
                    <div className="flex flex-wrap gap-8">
                        <Button
                            variant="ghost"
                            icon="plus"
                            onClick={() => setModels([...models, { id: '', name: 'Chat model', kind: 'chat', steps: [{ provider: '', model: '' }], rules: [], reader: null }])}
                        >
                            Add chat model
                        </Button>
                        <Button
                            variant="ghost"
                            icon="plus"
                            onClick={() => setModels([...models, { id: '', name: 'Image model', kind: 'image', steps: [{ provider: '', model: '' }], rules: [], reader: null }])}
                        >
                            Add image model
                        </Button>
                    </div>
                </Section>
                <Section title="How it chooses" description="Rules run in order; the first fitting rule picks the model.">
                    <p className="type-ui text-muted">Each message is sent to the first fitting rule, then the usual model, then fallbacks. Failed models are skipped and paused.</p>
                </Section>
                {!isNew && (
                    <Section title="Roles that allow this collection">
                        {collection.roles.length === 0 ? <p className="type-ui text-muted">No role lists this collection.</p> : (
                            <EntryList aria-label="Roles">
                                {collection.roles.map((role) => <EntryRow key={role.role_id} name={role.name} fact="Allows" />)}
                            </EntryList>
                        )}
                    </Section>
                )}
                {(dirty || isNew) && <div className="flex gap-8"><Button disabled={saving} onClick={() => void save()}>{isNew ? 'Create collection' : 'Save'}</Button><Button variant="ghost" onClick={() => { setName(originalName); setModels(originalModels) }}>Discard</Button></div>}
            </Sections>
            {!isNew && <Button variant="ghost" onClick={() => setDeleting(true)}>Delete collection</Button>}
            <Dialog open={deleting} title={`Delete ${collection.name}?`} confirmLabel="Delete" onConfirm={async () => {
                setDeleting(false)
                try {
                    if (busy) return toast.error('Used by agents', collection.used_by.map((a) => a.name).join(', '))
                    await deleteCollection(collection.id)
                    navigate('/settings/providers')
                } catch (e) { toast.error('Couldn’t delete the collection', e instanceof Error ? e.message : undefined) }
            }} onCancel={() => setDeleting(false)}>
                {busy ? `Used by ${collection.used_by.map((a) => a.name).join(', ')}. Saving without the model or deleting needs confirmation.` : 'No agent uses this collection.'}
            </Dialog>
            <CollectionMark name={collection.name} className="hidden" />
        </PageFrame>
    )
}
