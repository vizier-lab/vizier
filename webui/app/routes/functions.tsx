import { Button, Dialog, EntryList, EntryRow, IconButton, Notice, Skeleton, Switch, TextField } from '@vizier/design'
import { useCallback, useEffect, useState } from 'react'
import { useParams } from 'react-router'
import { ApiError } from '../api/client'
import {
    listFunctions,
    setFunctionEnabled,
    updateFunctionCategory,
    type FunctionCategory,
    type FunctionList,
    type FunctionSummary,
} from '../api/endpoints/functions'
import { canManageFunctions } from '../lib/access'
import { NAME_PATTERN, trouble } from '../lib/functions'
import { FindBar, Group, PageEmpty, PagedGroup, Section, Sections, hit, needsSearch, useGo, useListView } from '../screens/shared/Entries'
import { PageFrame } from '../screens/shared/PageFrame'
import { useAgents } from '../stores/agents'
import { toast } from '../stores/toasts'

const messageOf = (e: unknown, fallback: string) => (e instanceof Error && e.message ? e.message : fallback)

/**
 * An agent's functions: the tools it saved from its own scripts, grouped by category.
 * The agent makes them; people who can edit the agent switch them off, rename categories, and
 * edit, roll back or delete one from its own page.
 */
export default function Functions() {
    const { agentId = '' } = useParams()
    const agent = useAgents((s) => s.agents.find((a) => a.agent_id === agentId))
    const canEdit = agent ? canManageFunctions(agent) : false
    const go = useGo()
    const view = useListView()
    const [list, setList] = useState<FunctionList | null>(null)
    const [error, setError] = useState<unknown>()
    const [editing, setEditing] = useState<FunctionCategory | null>(null)

    const load = useCallback(() => {
        listFunctions(agentId).then(
            (l) => {
                setList(l)
                setError(undefined)
            },
            setError
        )
    }, [agentId])

    useEffect(load, [load])

    const toggle = async (fn: FunctionSummary, enabled: boolean) => {
        try {
            await setFunctionEnabled(agentId, fn.id, enabled)
            load()
        } catch (e) {
            toast.error(`Couldn’t switch ${fn.call_as} ${enabled ? 'on' : 'off'}`, messageOf(e, ''))
        }
    }

    const notFound = error instanceof ApiError && error.status === 404
    const categories = list?.categories.filter((c) => c.tools.length > 0) ?? []
    const all = categories.flatMap((c) => c.tools)
    const many = needsSearch(all.length)
    const broken = all.filter(trouble)

    const row = (fn: FunctionSummary) => {
        const wrong = trouble(fn)
        return (
            <EntryRow
                key={fn.id}
                mono
                name={fn.name}
                detail={fn.description}
                fact={wrong}
                tone={wrong ? 'failed' : undefined}
                off={!fn.enabled}
                action={<Switch checked={fn.enabled} disabled={!canEdit} aria-label={`${fn.name} on`} onCheckedChange={(on) => void toggle(fn, on)} />}
                {...go(`/${agentId}/functions/${encodeURIComponent(fn.name)}`)}
            />
        )
    }
    const rename = (c: FunctionCategory) => canEdit && <IconButton size="sm" variant="ghost" icon="pencil" aria-label={`Edit category ${c.name}`} title={`Edit category ${c.name}`} onClick={() => setEditing(c)} />

    return (
        <PageFrame title="Functions" width="column">
            {notFound ? (
                <PageEmpty kind="error" title="This agent isn’t there" message="It may have been deleted, or you can’t see it." />
            ) : error && !list ? (
                <PageEmpty kind="error" title="Couldn’t load the functions" message={messageOf(error, '')} action={<Button onClick={load}>Retry</Button>} />
            ) : !list ? (
                <Skeleton lines={5} />
            ) : all.length === 0 ? (
                <PageEmpty
                    icon="functions"
                    title="No functions yet"
                    message="A function is a script the agent saved to run again by name, from a conversation or a dream. The agent makes them; you can switch them off, edit, roll back or delete them."
                />
            ) : (
                <>
                    {many && <FindBar label="Search functions" value={view.q} onValueChange={view.setQ} />}
                    {view.q ? (
                        <PagedGroup label="Functions found" items={all.filter((f) => hit(view.q, f.name, f.category, f.description))} render={row} page={view.page} onPage={view.setPage} />
                    ) : many ? (
                        <Sections>
                            {broken.length > 0 && (
                                <Section title="Needs a look">
                                    <Group label="Needs a look" items={broken} render={row} />
                                </Section>
                            )}
                            <Section title="Categories">
                                <EntryList aria-label="Categories">
                                    {categories.map((c) => (
                                        <EntryRow key={c.name} name={c.name} detail={c.description} fact={c.tools.length} action={rename(c)}>
                                            <div className="pt-10">
                                                <Group label={c.name} items={c.tools} render={row} />
                                            </div>
                                        </EntryRow>
                                    ))}
                                </EntryList>
                            </Section>
                        </Sections>
                    ) : (
                        <Sections>
                            {categories.map((c) => (
                                <Section
                                    key={c.name}
                                    title={
                                        <span className="flex items-center gap-4">
                                            <span className="min-w-0 truncate">{c.name}</span>
                                            {rename(c)}
                                        </span>
                                    }
                                    description={c.description}
                                >
                                    <Group label={c.name} items={c.tools} render={row} />
                                </Section>
                            ))}
                        </Sections>
                    )}
                </>
            )}

            <Dialog open={editing !== null} title={`Category ${editing?.name ?? ''}`} confirmLabel="" onConfirm={() => {}} onCancel={() => setEditing(null)}>
                {editing && (
                    <CategoryForm
                        category={editing}
                        onCancel={() => setEditing(null)}
                        onSave={async (change) => {
                            await updateFunctionCategory(agentId, editing.name, change)
                            setEditing(null)
                            toast.success('Category saved', 'The agent sees the change from its next turn.')
                            load()
                        }}
                    />
                )}
            </Dialog>
        </PageFrame>
    )
}

type CategoryFormProps = {
    category: FunctionCategory
    onCancel: () => void
    onSave: (change: { description?: string; new_name?: string }) => Promise<void>
}

/** Rename or redescribe a category. Functions keep their names. */
function CategoryForm({ category, onCancel, onSave }: CategoryFormProps) {
    const [name, setName] = useState(category.name)
    const [description, setDescription] = useState(category.description)
    const [busy, setBusy] = useState(false)
    const [problem, setProblem] = useState<string>()
    const nameOk = NAME_PATTERN.test(name)
    const changed = name !== category.name || description.trim() !== category.description
    const canSave = nameOk && description.trim().length > 0 && changed && !busy

    const submit = async () => {
        setBusy(true)
        setProblem(undefined)
        try {
            await onSave({
                new_name: name !== category.name ? name : undefined,
                description: description.trim() !== category.description ? description.trim() : undefined,
            })
        } catch (e) {
            setProblem(e instanceof ApiError && e.status === 409 ? `There is already a category named ${name}.` : messageOf(e, 'It wasn’t saved.'))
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
            {problem && <Notice tone="failed" title="It wasn’t saved">{problem}</Notice>}
            <TextField
                label="Name"
                mono
                value={name}
                autoComplete="off"
                spellCheck={false}
                helper={nameOk ? 'Functions keep their names when their category is renamed.' : 'Lower-case letters, digits and _, starting with a letter.'}
                invalid={!nameOk}
                onChange={(e) => setName(e.target.value)}
            />
            <TextField label="Description" value={description} helper="One line saying what the category is for." onChange={(e) => setDescription(e.target.value)} />
            <p className="type-small-para text-muted">The agent sees the change from its next turn.</p>
            <div className="flex justify-end gap-10">
                <Button type="button" variant="ghost" onClick={onCancel} disabled={busy}>
                    Cancel
                </Button>
                <Button type="submit" variant="primary" loading={busy} disabled={!canSave}>
                    Save
                </Button>
            </div>
        </form>
    )
}
