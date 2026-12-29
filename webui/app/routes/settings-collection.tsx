import { Button, CollectionMark, CollectionModelEditor, Dialog, EntryList, EntryRow, Skeleton } from '@vizier/design'
import { useEffect, useState } from 'react'
import { useNavigate, useParams } from 'react-router'
import { getCollection, updateCollection, deleteCollection, type CollectionModel, type CollectionDetail } from '../api/endpoints/collections'
import { Section, Sections } from '../screens/shared/Entries'
import { PageFrame } from '../screens/shared/PageFrame'
import { toast } from '../stores/toasts'

/** One collection: its models, rules, roles and deletion. */
export default function SettingsCollection() {
    const { collectionId = '' } = useParams()
    const navigate = useNavigate()
    const [collection, setCollection] = useState<CollectionDetail | null>(null)
    const [name, setName] = useState('')
    const [models, setModels] = useState<CollectionModel[]>([])
    const [saving, setSaving] = useState(false)
    const [deleting, setDeleting] = useState(false)

    useEffect(() => {
        getCollection(collectionId).then(
            (c) => { setCollection(c); setName(c.name); setModels(c.models) },
            () => toast.error('Couldn’t load the collection')
        )
    }, [collectionId])

    if (!collection) return <PageFrame title="Collection" width="column" back={{ href: '/settings/providers', label: 'Providers' }}><Skeleton variant="sections" /></PageFrame>
    const busy = collection.used_by.length > 0
    const dirty = name !== collection.name || JSON.stringify(models) !== JSON.stringify(collection.models)

    const save = async () => {
        setSaving(true)
        try {
            const saved = await updateCollection(collection.id, { name, models })
            setCollection(saved); setName(saved.name); setModels(saved.models); toast.success('Collection saved')
        } catch (e) { toast.error('Couldn’t save the collection', e instanceof Error ? e.message : undefined) }
        finally { setSaving(false) }
    }

    return (
        <PageFrame title={collection.name} width="column" back={{ href: '/settings/providers', label: 'Providers' }}>
            <Sections>
                <Section title="Name">
                    <input aria-label="Collection name" className="h-40 w-full rounded-md border border-border well px-12 type-body" value={name} onChange={(e) => setName(e.target.value)} />
                </Section>
                <Section title="Models" description="The usual model, its fallbacks, rules and reader.">
                    <CollectionModelEditor
                        models={models as never}
                        onChange={(next) => setModels(next as never)}
                        warnings={collection.unavailable.map((r) => `${r.provider}/${r.model} is skipped: not connected here.`)}
                    />
                    <Button
                        variant="ghost"
                        icon="plus"
                        onClick={() => setModels([...models, { id: '', name: 'Image model', kind: 'image', steps: [], rules: [], reader: null }])}
                    >
                        Add image model
                    </Button>
                </Section>
                <Section title="How it chooses" description="Rules run in order; the first fitting rule picks the model.">
                    <p className="type-ui text-muted">Each message is sent to the first fitting rule, then the usual model, then fallbacks. Failed models are skipped and paused.</p>
                </Section>
                <Section title="Roles that allow this collection">
                    {collection.roles.length === 0 ? <p className="type-ui text-muted">No role lists this collection.</p> : (
                        <EntryList aria-label="Roles">
                            {collection.roles.map((role) => <EntryRow key={role.role_id} name={role.name} fact="Allows" />)}
                        </EntryList>
                    )}
                </Section>
                {dirty && <div className="flex gap-8"><Button disabled={saving} onClick={() => void save()}>Save</Button><Button variant="ghost" onClick={() => { setName(collection.name); setModels(collection.models) }}>Discard</Button></div>}
            </Sections>
            <Button variant="ghost" onClick={() => setDeleting(true)}>Delete collection</Button>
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
