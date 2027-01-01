import { Banner, Button, DiffView, EmptyState, SourceView } from '@vizier/design'
import { useEffect, useMemo, useState } from 'react'
import { parseUnifiedDiff } from '../../../lib/diff'
import { highlightCode } from '../../../lib/highlight'
import { scopeKey, type ProjectFile } from '../../../lib/projects'
import { ChangedOnDisk, editKey, projectHost, useProjects } from '../../../stores/projects'
import { toast } from '../../../stores/toasts'
import { Markdown } from '../../shared/Markdown'
import { useRead, useWorkspace } from '../workspace'

type Props = {
    path: string
    /** What was asked for is drawn: the place it was left at can be found again. */
    onReady: () => void
}

/** The file as it is on disk, read again whenever the folder changes. */
export function useFile(path: string, onReady: () => void) {
    const { scope, workspace } = useWorkspace()
    const read = useRead(`${scopeKey(scope)}:${path}`, workspace.version, async () => (await projectHost()).file(scope, path))
    const there = !!read.value
    // Only the first time: later reads change the words under the reader, not their place.
    useEffect(() => {
        if (there) onReady()
    }, [there]) // eslint-disable-line react-hooks/exhaustive-deps
    return { scope, ...read }
}

export function Unreadable({ path, message }: { path: string; message: string }) {
    return <EmptyState kind="error" className="m-auto" title={`${path} can’t be shown`} message={message} />
}

const extension = (path: string) => (path.includes('.') ? path.slice(path.lastIndexOf('.') + 1) : undefined)

/** The source with its changed lines marked. It is edited only once the person asks to. */
export function FileDocument({ path, onReady }: Props) {
    const { scope, value: file, error } = useFile(path, onReady)
    const edit = useProjects((s) => s.edits[editKey(scope, path)])
    const point = useProjects((s) => s.pointAt[scopeKey(scope)])
    const setEdit = (text: string | null, from?: ProjectFile) => useProjects.getState().edit(scope, path, text === null ? null : { text, sha256: from?.sha256 ?? edit?.sha256 ?? '' })
    const [saving, setSaving] = useState(false)
    const text = edit?.text ?? file?.text ?? ''
    const tokens = useMemo(() => highlightCode(text, extension(path)), [text, path])

    if (error) return <Unreadable path={path} message={error} />
    if (!file) return null
    if (file.text === null && !edit) return <Unreadable path={path} message={file.note ?? 'It isn’t text.'} />

    // Someone else, or the agent, wrote the file while it was being edited here.
    const moved = !!edit && edit.sha256 !== file.sha256
    const save = async () => {
        if (!edit) return
        setSaving(true)
        try {
            await (await projectHost()).save(scope, path, edit.text, edit.sha256)
            setEdit(null)
        } catch (e) {
            if (e instanceof ChangedOnDisk) void useProjects.getState().refresh(scope)
            else toast.error('Not saved', e instanceof Error ? e.message : undefined)
        } finally {
            setSaving(false)
        }
    }

    return (
        <>
            <div className="sticky top-0 z-1 flex min-h-34 shrink-0 items-center gap-8 bg-panel px-16 py-4 sm:px-24">
                <span className="min-w-0 flex-1 truncate type-mono-xs text-faint" title={path}>
                    {path}
                </span>
                {edit ? (
                    <>
                        <Button size="sm" variant="ghost" onClick={() => setEdit(null)}>
                            Cancel
                        </Button>
                        <Button size="sm" variant="primary" loading={saving} disabled={moved || edit.text === file.text} onClick={() => void save()}>
                            Save
                        </Button>
                    </>
                ) : (
                    <Button size="sm" variant="ghost" icon="pencil" onClick={() => setEdit(file.text ?? '', file)}>
                        Edit
                    </Button>
                )}
            </div>
            {moved && (
                <Banner
                    tone="failed"
                    className="mx-16 mb-8 sm:mx-24"
                    title="This file changed while you were editing it"
                    message="Nothing of yours is saved yet. Keep yours to write over what is there now, or drop it and read the file."
                    actions={
                        <>
                            <Button size="sm" onClick={() => setEdit(null)}>
                                Drop mine
                            </Button>
                            <Button size="sm" onClick={() => setEdit(edit.text, file)}>
                                Keep mine
                            </Button>
                        </>
                    }
                />
            )}
            <SourceView
                label={path}
                code={text}
                tokens={tokens}
                marks={edit ? undefined : file.marks}
                highlight={!edit && point?.path === path ? point.lines : undefined}
                onChange={edit ? (next) => setEdit(next) : undefined}
            />
        </>
    )
}

export function DiffDocument({ path, onReady }: Props) {
    const { scope, workspace } = useWorkspace()
    const { value, error } = useRead(`${scopeKey(scope)}:diff:${path}`, workspace.version, async () => ({ diff: await (await projectHost()).diff(scope, path) }))
    const lines = useMemo(() => parseUnifiedDiff(value?.diff ?? ''), [value])
    const there = !!value
    useEffect(() => {
        if (there) onReady()
    }, [there]) // eslint-disable-line react-hooks/exhaustive-deps
    if (error) return <Unreadable path={path} message={error} />
    if (!value) return null
    if (!lines.length) return <EmptyState kind="no-results" icon="git-branch" className="m-auto" title="No changes" message="This file is as it was last committed." />
    return <DiffView variant="code" title={path} lines={lines} className="px-16 py-12 sm:px-24" />
}

/** Prose, read as it is meant to look. */
export function MarkdownDocument({ path, onReady }: Props) {
    const { value: file, error } = useFile(path, onReady)
    if (error || file?.text === null) return <Unreadable path={path} message={error ?? file?.note ?? 'It isn’t text.'} />
    if (!file) return null
    return (
        <article className="mx-auto w-full max-w-3xl px-16 py-20 sm:px-24">
            <Markdown size="document">{file.text ?? ''}</Markdown>
        </article>
    )
}
