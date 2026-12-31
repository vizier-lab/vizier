import { EmptyState, FileTree, Icon, Select, type FileTreeNode } from '@vizier/design'
import { provenOf, scopeKey, type ProjectSpec } from '../../lib/projects'
import { projectHost, useProjects } from '../../stores/projects'
import { baseName, dirName, useRead, useShowFromPanel, useWorkspace } from './workspace'

const nothing = new Set<string>()

/** "specs/drops/spec.md" is "drops": the folder says what it is about, not the file. */
const nameOf = (path: string) => (baseName(path) === 'spec.md' ? baseName(dirName(path)) : baseName(path).replace(/\.md$/, ''))

/** The spec this conversation works on, with its tasks. Without one, that is said and nothing is asked. */
export function SpecSideTab() {
    const { scope, view, workspace } = useWorkspace()
    const { specs } = workspace
    const path = view.spec && specs.includes(view.spec) ? view.spec : (specs[0] ?? null)
    const { value: spec } = useRead(`${scopeKey(scope)}:side:${path}`, workspace.version, async () => (path ? (await projectHost()).spec(scope, path) : null))
    const { view: change } = useProjects.getState()
    const show = useShowFromPanel()

    if (!workspace.state) return null
    if (!path)
        return (
            <EmptyState
                icon="list-checks"
                className="my-auto"
                title="No spec here"
                message="Small changes don’t need one. For something larger, type /specify in your message and say what must be true."
            />
        )

    const files: FileTreeNode[] = [
        { id: path, kind: 'file', icon: 'list-checks', mono: true, label: baseName(path), meta: spec?.requirements.length ? figure(spec) : undefined },
        ...(spec?.beside ?? []).map((p): FileTreeNode => ({ id: p, kind: 'file', icon: 'file-text', mono: true, label: baseName(p) })),
    ]
    const tasks = spec?.tasks ?? []
    return (
        <>
            {specs.length > 1 && (
                <Select aria-label="Spec" value={path} options={specs.map((value) => ({ value, label: nameOf(value) }))} onChange={(next) => change(scope, { spec: next })} />
            )}
            <FileTree
                className="-mx-8"
                label="Spec files"
                nodes={files}
                expanded={nothing}
                onToggle={() => {}}
                selectedId={view.main === 'review' ? (view.review.active ?? undefined) : undefined}
                onSelect={(node) => show(scope, node.id)}
            />
            {tasks.length > 0 && (
                <section aria-labelledby="spec-tasks" className="flex flex-col gap-2 border-t border-border pt-16">
                    <div className="flex items-baseline justify-between pb-6">
                        <h3 id="spec-tasks" className="type-ui-strong text-fg">
                            Tasks
                        </h3>
                        <span className="type-mono-xs text-faint">
                            {tasks.filter((t) => t.done).length}/{tasks.length} done
                        </span>
                    </div>
                    <ul className="flex flex-col gap-2">
                        {tasks.map((t) => (
                            <li key={t.id} className="flex items-start gap-10 py-6">
                                <Icon name={t.done ? 'circle-check' : 'square'} size={14} tone={t.done ? 'muted' : 'faint'} className="mt-2" />
                                <span className={`min-w-0 flex-1 type-ui-para ${t.done ? 'text-muted' : 'text-fg'}`}>
                                    <span className="sr-only">{t.done ? 'Done: ' : 'To do: '}</span>
                                    {t.text}
                                </span>
                                {t.requirement && (
                                    <button
                                        type="button"
                                        title={`Show ${t.requirement} in the spec`}
                                        onClick={() => show(scope, path, { requirement: t.requirement })}
                                        className="h-18 shrink-0 rounded-xs border border-border px-6 type-mono-xs text-muted hover:bg-raised hover:text-fg"
                                    >
                                        {t.requirement}
                                    </button>
                                )}
                            </li>
                        ))}
                    </ul>
                </section>
            )}
        </>
    )
}

const figure = (spec: ProjectSpec) => {
    const { done, total } = provenOf(spec)
    return `${done}/${total} proven`
}
