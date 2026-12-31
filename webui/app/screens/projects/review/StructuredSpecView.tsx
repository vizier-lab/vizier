import { Button, Icon, RequirementRow } from '@vizier/design'
import { useEffect, useState } from 'react'
import { provenOf, scopeKey, type Requirement } from '../../../lib/projects'
import { projectHost, useProjects } from '../../../stores/projects'
import { toast } from '../../../stores/toasts'
import { Markdown } from '../../shared/Markdown'
import { useRead, useWorkspace } from '../workspace'
import { Unreadable } from './documents'

/** One line, with its commands as code. */
const Why = ({ text }: { text: string }) => text.split('`').map((part, i) => (i % 2 ? <code key={i} className="type-code">{part}</code> : part))

/** A spec by what must be true: each requirement with how it is checked and what its status rests on. */
export function StructuredSpecView({ path, onReady }: { path: string; onReady: () => void }) {
    const { scope, workspace } = useWorkspace()
    const key = scopeKey(scope)
    const { value: spec, error } = useRead(`${key}:spec:${path}`, workspace.version, async () => (await projectHost()).spec(scope, path))
    const point = useProjects((s) => s.pointAt[key])
    const { show } = useProjects.getState()
    const [open, setOpen] = useState<string | null>(null)
    const [confirming, setConfirming] = useState<string | null>(null)
    const there = !!spec
    const wanted = point?.path === path ? point : undefined

    useEffect(() => {
        if (there) onReady()
    }, [there]) // eslint-disable-line react-hooks/exhaustive-deps
    // Asked for from a task: opened, and brought into view.
    useEffect(() => {
        if (!there || !wanted?.requirement) return
        setOpen(wanted.requirement)
        document.querySelector(`[data-requirement="${CSS.escape(wanted.requirement)}"]`)?.scrollIntoView({ block: 'center' })
    }, [there, wanted?.at]) // eslint-disable-line react-hooks/exhaustive-deps

    if (error) return <Unreadable path={path} message={error} />
    if (!spec) return null

    const confirm = async (r: Requirement) => {
        setConfirming(r.id)
        try {
            await (await projectHost()).confirm(scope, path, r.id)
        } catch (e) {
            toast.error('Not confirmed', e instanceof Error ? e.message : undefined)
        } finally {
            setConfirming(null)
        }
    }

    const proven = provenOf(spec)
    return (
        <article className="mx-auto flex w-full max-w-3xl flex-col gap-24 px-16 py-20 sm:px-24">
            <header className="flex flex-col gap-8">
                <h1 className="type-title text-fg">{spec.title}</h1>
                {spec.summary && <p className="type-body-para text-muted">{spec.summary}</p>}
            </header>

            <section aria-labelledby="spec-requirements" className="flex flex-col gap-4 border-t border-border pt-20">
                <div className="flex items-baseline justify-between gap-12">
                    <h2 id="spec-requirements" className="type-ui-strong text-fg">
                        What must be true
                    </h2>
                    {proven.total > 0 && (
                        <span className="type-mono-xs text-faint">
                            {proven.done}/{proven.total} proven
                        </span>
                    )}
                </div>
                {spec.requirements.map((r) => (
                    <RequirementRow
                        key={r.id}
                        id={r.id}
                        status={r.status}
                        check={r.check}
                        why={<Why text={r.why} />}
                        files={r.files}
                        onOpenFile={(file) => show(scope, file)}
                        open={open === r.id}
                        onOpenChange={(now) => setOpen(now ? r.id : null)}
                        className="-mx-8"
                        action={
                            r.confirmable ? (
                                <Button size="sm" icon="check" loading={confirming === r.id} onClick={() => void confirm(r)}>
                                    It holds
                                </Button>
                            ) : undefined
                        }
                    >
                        {r.text}
                    </RequirementRow>
                ))}
                {!spec.requirements.length && (
                    <p className="flex items-center gap-8 type-small text-muted">
                        <Icon name="info" size={13} tone="faint" />
                        No requirements were found in this file. A requirement is a list item that begins with a bold id, such as <code className="type-code">**R1**</code>.
                    </p>
                )}
            </section>

            {spec.sections.map((s) => (
                <section key={s.heading} className="flex flex-col gap-8 border-t border-border pt-20">
                    <h2 className="type-ui-strong text-fg">{s.heading}</h2>
                    <Markdown size="document">{s.body}</Markdown>
                </section>
            ))}
        </article>
    )
}
