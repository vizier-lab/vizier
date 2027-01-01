import { Button, Icon, IdTag, RequirementRow, SettleCard } from '@vizier/design'
import { useEffect, useState, type ReactNode } from 'react'
import { isQuestions, provenOf, type ProjectSpec, type Requirement, type Scenario, type SpecOpen } from '../../../lib/projects'
import { projectHost, useProjects } from '../../../stores/projects'
import { Markdown } from '../../shared/Markdown'
import { attempt, useQuote, useSpec, useTellAgent } from '../useSpec'
import { useWorkspace } from '../workspace'
import { Unreadable } from './documents'
import { StoryMockup, useOpenMockup } from './mockups'
import { usePoint } from './usePoint'

/** One line, with its commands as code. */
const Why = ({ text }: { text: string }) => text.split('`').map((part, i) => (i % 2 ? <code key={i} className="type-code">{part}</code> : part))

/** "GIVEN dark is chosen, WHEN …" as a sentence, its three words set apart. */
function Case({ text }: { text: string }) {
    const parts = text.replace(/\*\*(given|when|then|and)\*\*/gi, (_, word: string) => word.toUpperCase()).split(/\b(GIVEN|WHEN|THEN)\b/)
    return parts.map((part, i) => (i % 2 ? <span key={i} className="text-muted">{i === 1 && !parts[0].trim() ? part[0] + part.slice(1).toLowerCase() : part.toLowerCase()}</span> : part))
}

/** A spec for its readers: each story with its mockup and what must be true, and whether it is. How that is checked is in the plan. */
export function StructuredSpecView({ path, onReady }: { path: string; onReady: () => void }) {
    const { value: spec, error } = useSpec(path)
    const [open, setOpen] = useState<string | null>(null)
    const there = !!spec
    useEffect(() => {
        if (there) onReady()
    }, [there]) // eslint-disable-line react-hooks/exhaustive-deps
    // A scenario is inside its requirement.
    usePoint(path, there, (id) => setOpen(id.split('.')[0]))
    if (error) return <Unreadable path={path} message={error} />
    if (!spec) return null

    const row = (r: Requirement) => <Row key={r.id} spec={spec} requirement={r} open={open === r.id} onOpenChange={(now) => setOpen(now ? r.id : null)} />
    const criteria = spec.requirements.filter((r) => r.id.startsWith('SC-'))
    const loose = spec.requirements.filter((r) => !r.story && !criteria.includes(r))
    const proven = provenOf(spec)
    return (
        <article className="mx-auto flex w-full max-w-3xl flex-col gap-24 px-16 py-20 sm:px-24">
            <header className="flex flex-col gap-8">
                <h1 className="type-title text-fg">{spec.title}</h1>
                {spec.summary && <p className="type-body-para text-muted">{spec.summary}</p>}
                <p className="flex gap-14 type-small text-faint">
                    <span>{spec.agreed ? 'Agreed' : 'Draft'}</span>
                    {spec.agreed && proven.total > 0 && (
                        <span>
                            {proven.done}/{proven.total} proven
                        </span>
                    )}
                </p>
            </header>
            <Settle spec={spec} />
            {spec.mockups.filter((m) => !m.story).map((m) => (
                <StoryMockup key={m.target} spec={spec} mockup={m} />
            ))}
            {spec.stories.map((story) => {
                const mine = spec.requirements.filter((r) => r.story === story.id)
                const done = mine.filter((r) => r.status === 'proven').length
                return (
                    <Part key={story.id} id={story.id} title={story.title} meta={[story.priority, spec.agreed && mine.length ? `${done}/${mine.length} proven` : ''].filter(Boolean).join(' · ')} tag={story.id}>
                        {story.text && <Markdown size="document">{story.text}</Markdown>}
                        {spec.mockups.filter((m) => m.story === story.id).map((m) => (
                            <StoryMockup key={m.target} spec={spec} mockup={m} />
                        ))}
                        <div>{mine.map(row)}</div>
                    </Part>
                )
            })}
            {loose.length > 0 && (
                <Part id="requirements" title="What must be true">
                    <div>{loose.map(row)}</div>
                </Part>
            )}
            {!spec.requirements.length && (
                <p className="flex items-center gap-8 type-small text-muted">
                    <Icon name="info" size={13} tone="faint" />
                    No requirements were found in this file. A requirement is a list item that begins with a bold id, such as <code className="type-code">**FR-001**</code>.
                </p>
            )}
            {criteria.length > 0 && (
                <Part id="Success criteria" title="Success criteria">
                    <div>{criteria.map(row)}</div>
                </Part>
            )}
            {spec.sections.map((s) => (
                <Part key={s.heading} id={s.heading} title={s.heading}>
                    {s.body && <Markdown size="document">{s.body}</Markdown>}
                    {isQuestions(s.heading) && <Questions spec={spec} />}
                </Part>
            ))}
        </article>
    )
}

/** What the spec leaves open, each with its answer to give. */
function Questions({ spec }: { spec: ProjectSpec }) {
    const { scope } = useWorkspace()
    const quote = useQuote()
    return (
        <ul className="flex flex-col">
            {spec.questions.map((q) => (
                <li key={q.id} data-requirement={q.id} className="flex flex-wrap items-start gap-x-10 gap-y-6 py-8">
                    <IdTag>{q.id}</IdTag>
                    <span className="min-w-160 flex-1 type-ui-para text-fg">{q.text}</span>
                    {q.requirement && (
                        <IdTag title={`Show ${q.requirement}`} onClick={() => useProjects.getState().show(scope, spec.path, { requirement: q.requirement })}>
                            {q.requirement}
                        </IdTag>
                    )}
                    {quote && (
                        <Button size="sm" onClick={() => quote(spec.path, `${q.id}: ${q.text}`)}>
                            Answer
                        </Button>
                    )}
                </li>
            ))}
        </ul>
    )
}

/** One part of a document, under its heading. */
export function Part({ id, title, tag, meta, children }: { id: string; title: string; tag?: string; meta?: ReactNode; children: ReactNode }) {
    return (
        <section data-heading={id} aria-label={title} className="flex scroll-mt-8 flex-col gap-8 border-t border-border pt-20">
            <div className="flex items-baseline gap-10">
                {tag && <span className="type-mono-xs text-faint">{tag}</span>}
                <h2 className="min-w-0 flex-1 type-ui-strong text-fg">{title}</h2>
                {meta && <span className="shrink-0 type-mono-xs text-faint">{meta}</span>}
            </div>
            {children}
        </section>
    )
}

function Row({ spec, requirement: r, open, onOpenChange }: { spec: ProjectSpec; requirement: Requirement; open: boolean; onOpenChange: (open: boolean) => void }) {
    const { scope } = useWorkspace()
    const { show } = useProjects.getState()
    const [confirming, setConfirming] = useState<string | null>(null)
    const plan = spec.documents.find((d) => d.kind === 'plan')
    // A spec that writes its checks beside its requirements is read with them.
    const inPlain = r.scenarios.length > 0 || spec.stories.length > 0
    const holds = (of: Requirement | Scenario) => {
        if (!of.confirmable) return undefined
        const confirm = async () => {
            setConfirming(of.id)
            await attempt('Not confirmed', async () => (await projectHost()).confirm(scope, spec.path, of.id))
            setConfirming(null)
        }
        return (
            <Button size="sm" icon="check" loading={confirming === of.id} onClick={() => void confirm()}>
                It holds
            </Button>
        )
    }
    return (
        <RequirementRow
            id={r.id}
            status={r.status}
            check={r.check}
            why={<Why text={r.why} />}
            files={r.files}
            onOpenFile={(file) => show(scope, file)}
            scenarios={r.scenarios.map((s) => ({ id: s.id, text: <Case text={s.text} />, status: s.status, why: <Why text={s.why} />, action: holds(s) }))}
            onHowChecked={inPlain && plan ? () => show(scope, plan.path, { heading: 'Checks' }) : undefined}
            open={open}
            onOpenChange={onOpenChange}
            className="-mx-8"
            action={r.scenarios.length ? undefined : holds(r)}
        >
            {r.text}
        </RequirementRow>
    )
}

/** What waits for the person before they can agree, and the step itself. */
function Settle({ spec }: { spec: ProjectSpec }) {
    const { scope } = useWorkspace()
    const tell = useTellAgent()
    const openMockup = useOpenMockup()
    const [agreeing, setAgreeing] = useState(false)
    const { to_settle: open } = spec
    if (spec.agreed && !open.length) return null

    const action = (o: SpecOpen) => {
        if (o.kind === 'question')
            return (
                <Button size="sm" onClick={() => useProjects.getState().show(scope, spec.path, { requirement: o.id })}>
                    Look
                </Button>
            )
        if (o.kind === 'scenario')
            return (
                <Button size="sm" onClick={() => tell(`${o.id} in ${spec.path} has no scenario. Write at least one.`)}>
                    Ask for one
                </Button>
            )
        const m = spec.mockups.find((m) => m.target === o.id)
        return m && m.state !== 'missing' ? (
            <Button size="sm" onClick={() => openMockup(m)}>
                Look
            </Button>
        ) : undefined
    }
    const agree = async () => {
        setAgreeing(true)
        await attempt('Not agreed', async () => (await projectHost()).agree(scope, spec.path))
        setAgreeing(false)
    }
    const things = `${open.length} ${open.length === 1 ? 'thing' : 'things'} to settle`
    return (
        <SettleCard
            data-heading="settle"
            title={!open.length ? 'Nothing is left to settle' : spec.agreed ? things : `${things} before you can agree`}
            items={open.map((o) => ({ key: `${o.kind}:${o.id}`, tag: o.kind === 'mockup' ? spec.mockups.find((m) => m.target === o.id)?.story : o.id, text: o.text, action: action(o) }))}
            action={
                spec.agreed ? undefined : (
                    <Button size="sm" variant="primary" disabled={open.length > 0} loading={agreeing} onClick={() => void agree()}>
                        Agree to this spec
                    </Button>
                )
            }
        />
    )
}
