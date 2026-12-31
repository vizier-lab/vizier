import { EmptyState, FileTree, FilterTabs, type FileTreeNode } from '@vizier/design'
import { useEffect, useMemo, useState } from 'react'
import type { ChangedFile, TreeEntry } from '../../lib/projects'
import { projectHost, useProjects } from '../../stores/projects'
import { baseName, dirName, useShowFromPanel, useWorkspace } from './workspace'

const LETTER = { add: 'A', mod: 'M', del: 'D' } as const
const SAID = { add: 'Added', mod: 'Changed', del: 'Deleted' } as const

/** "M +12 −3", as git says it. */
function Change({ file }: { file: ChangedFile }) {
    return (
        <span className="flex items-center gap-6" title={SAID[file.kind]}>
            {file.added > 0 && <span className="text-live-text">+{file.added}</span>}
            {file.removed > 0 && <span className="text-failed-text">−{file.removed}</span>}
            <span aria-hidden className="w-8 text-center text-muted">
                {LETTER[file.kind]}
            </span>
            <span className="sr-only">{SAID[file.kind]}</span>
        </span>
    )
}

/** Every file of the folder, with what has changed since the last commit. */
export function FilesSideTab() {
    const { scope, view, workspace } = useWorkspace()
    const { changedOnly, folders } = view
    const [read, setRead] = useState<Record<string, TreeEntry[]>>({})
    const expanded = useMemo(() => new Set(folders), [folders])
    const changed = workspace.state?.changed ?? []
    const { view: change } = useProjects.getState()
    const show = useShowFromPanel()

    // What is open is read, and read again when the folder changes; a folder is asked for as it opens.
    const { agentId, projectId, topicId } = scope
    useEffect(() => {
        let alive = true
        void projectHost().then((host) =>
            Promise.all(['', ...folders].map(async (path) => [path, await host.tree({ agentId, projectId, topicId }, path).catch(() => [])] as const)).then(
                (all) => alive && setRead(Object.fromEntries(all))
            )
        )
        return () => {
            alive = false
        }
    }, [agentId, projectId, topicId, folders, workspace.version])

    const node = (e: TreeEntry): FileTreeNode => {
        if (e.kind === 'folder') {
            const inside = changed.filter((f) => f.path.startsWith(`${e.path}/`)).length
            return { id: e.path, kind: 'folder', label: e.name, mono: true, meta: inside && !expanded.has(e.path) ? <span title={`${inside} changed inside`}>{inside}</span> : undefined, children: read[e.path]?.map(node) }
        }
        const here = changed.find((f) => f.path === e.path)
        return { id: e.path, kind: 'file', label: e.name, mono: true, meta: here && <Change file={here} /> }
    }
    const nodes = changedOnly
        ? changed.map((f): FileTreeNode => ({ id: f.path, kind: 'file', mono: true, meta: <Change file={f} />, label: <span title={f.path}>{baseName(f.path)} <span className="text-faint">{dirName(f.path)}</span></span> }))
        : (read[''] ?? []).map(node)

    if (workspace.error) return <EmptyState kind="error" className="my-auto" title="The folder can’t be read" message={workspace.error} />
    return (
        <>
            <FilterTabs
                aria-label="Files shown"
                className="self-start"
                options={[
                    { value: 'all', label: 'All' },
                    { value: 'changed', label: 'Changed', count: changed.length },
                ]}
                value={changedOnly ? 'changed' : 'all'}
                onChange={(v) => change(scope, { changedOnly: v === 'changed' })}
            />
            <FileTree
                className="-mx-8"
                label="Project files"
                nodes={nodes}
                expanded={expanded}
                onToggle={(path, open) => change(scope, (v) => ({ folders: [...v.folders.filter((f) => f !== path), ...(open ? [path] : [])] }))}
                selectedId={view.main === 'review' ? (view.review.active ?? undefined) : undefined}
                onSelect={(n) => n.kind === 'file' && show(scope, n.id, changedOnly ? { mode: 'diff' } : undefined)}
                empty={changedOnly ? <p className="px-8 py-12 type-small text-muted">Nothing has changed since the last commit.</p> : undefined}
            />
        </>
    )
}
