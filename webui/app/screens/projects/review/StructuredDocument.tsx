import { Button, Icon, IdTag, RequirementIcon, SettleCard, requirementWords } from '@vizier/design'
import { useEffect, useState } from 'react'
import { decisionState, partOf, sectionsOf, specOf, splitHeading, tableRows, type ProjectSpec, type SpecOpen, type SpecTask } from '../../../lib/projects'
import { useProjects } from '../../../stores/projects'
import { Markdown } from '../../shared/Markdown'
import { useSpec, useTellAgent } from '../useSpec'
import { baseName, useWorkspace } from '../workspace'
import { Decisions, SettleDecisions } from './decisions'
import { Unreadable, useFile } from './documents'
import { Part } from './StructuredSpecView'
import { usePoint } from './usePoint'

/** A document beside a spec, with what is known about it: the plan's checks as they stand, the tasks by story. */
export function StructuredDocument({ path, onReady }: { path: string; onReady: () => void }) {
    const { value: file, error } = useFile(path, onReady)
    const { value: spec, loading } = useSpec(specOf(path))
    const there = !!file && !loading
    // Until one is opened or closed, the first that needs an answer is open.
    const [opened, setOpened] = useState<string | null>()
    usePoint(path, there, setOpened)
    const inState = (...states: string[]) => spec?.decisions.find((d) => states.includes(decisionState(d)))?.id
    const firstOpen = inState('waiting', 'failed') ?? inState('asked') ?? null
    useEffect(() => {
        if (there) onReady()
    }, [there]) // eslint-disable-line react-hooks/exhaustive-deps
    if (error || file?.text === null) return <Unreadable path={path} message={error ?? file?.note ?? 'It isn’t text.'} />
    if (!file || loading) return null

    const kind = partOf(path)
    const { title, lead, sections } = sectionsOf(file.text ?? '')
    return (
        <article className="mx-auto flex w-full max-w-3xl flex-col gap-24 px-16 py-20 sm:px-24">
            <header className="flex flex-col gap-8">
                <h1 className="type-title text-fg">{title || baseName(path)}</h1>
                {lead && <Markdown size="document">{lead}</Markdown>}
                {kind === 'tasks' && spec && (
                    <p className="type-small text-faint">
                        {doneOf(spec.tasks)} done. A finished task proves nothing by itself: the checks do.
                    </p>
                )}
            </header>
            {spec && kind === 'plan' && <SettleDecisions spec={spec} path={path} />}
            {spec && <Gaps spec={spec} kinds={kind === 'plan' ? ['decision', 'design', 'check'] : kind === 'tasks' ? ['task', 'unknown'] : []} path={path} />}
            {spec && kind === 'tasks' && spec.tasks.some((t) => !t.group) && <Tasks spec={spec} tasks={spec.tasks.filter((t) => !t.group)} />}
            {sections.map(({ heading, body }) => {
                const { id, words } = splitHeading(heading)
                const mine = kind === 'tasks' && spec ? spec.tasks.filter((t) => t.group === heading) : []
                const what = heading.toLowerCase()
                return (
                    <Part key={heading} id={heading} title={words} tag={id} meta={mine.length ? doneOf(mine) : kind === 'plan' && what === 'key decisions' && spec?.decisions.length ? `${spec.decisions.filter((d) => decisionState(d) === 'approved').length}/${spec.decisions.length} approved` : undefined}>
                        {mine.length > 0 && spec ? (
                            <>
                                <Markdown size="document">{body.split('\n').filter((l) => !/^\s*- \[[ xX]\]/.test(l)).join('\n').trim()}</Markdown>
                                <Tasks spec={spec} tasks={mine} />
                            </>
                        ) : kind === 'plan' && what === 'what changes' && spec && tableRows(body).length ? (
                            <WhatChanges spec={spec} rows={tableRows(body)} />
                        ) : kind === 'plan' && what === 'key decisions' && spec?.decisions.length ? (
                            <Decisions spec={spec} path={path} open={opened === undefined ? firstOpen : opened} onOpenChange={setOpened} />
                        ) : kind === 'plan' && what === 'what it must stand up to' && spec && tableRows(body).length ? (
                            <Concerns spec={spec} rows={tableRows(body)} />
                        ) : kind === 'plan' && what === 'checks' && spec ? (
                            <Checks spec={spec} />
                        ) : (
                            <Markdown size="document">{body}</Markdown>
                        )}
                    </Part>
                )
            })}
        </article>
    )
}

export const doneOf = (tasks: SpecTask[]) => `${tasks.filter((t) => t.done).length}/${tasks.length}`

const IDS = /\b(?:(?:R|AD)\d+|(?:FR|SC)-\d+[a-z]?)(?:\.\d+)?\b/g

/** Goes to a requirement, or one scenario of it, in the spec; to a decision in the plan. */
export function RequirementTag({ spec, id }: { spec: string; id: string }) {
    const { scope } = useWorkspace()
    const inPlan = id.startsWith('AD')
    return (
        <IdTag title={`Show ${id} in the ${inPlan ? 'plan' : 'spec'}`} onClick={() => useProjects.getState().show(scope, inPlan ? spec.replace(/spec\.md$/, 'plan.md') : spec, { requirement: id })}>
            {id}
        </IdTag>
    )
}

function Gaps({ spec, kinds, path }: { spec: ProjectSpec; kinds: SpecOpen['kind'][]; path: string }) {
    const tell = useTellAgent()
    const gaps = spec.gaps.filter((g) => kinds.includes(g.kind))
    if (!gaps.length) return null
    return (
        <SettleCard
            title={gaps.length === 1 ? 'Something is missing here' : `${gaps.length} things are missing here`}
            items={gaps.map((g, i) => ({ key: String(i), tag: g.id, text: g.text }))}
            action={
                <Button size="sm" onClick={() => tell(`${path} leaves something out. Fix it:\n${gaps.map((g) => `- ${g.id ? `${g.id}: ` : ''}${g.text}`).join('\n')}`)}>
                    Ask the agent to fix this
                </Button>
            }
        />
    )
}

function WhatChanges({ spec, rows }: { spec: ProjectSpec; rows: string[][] }) {
    const { scope } = useWorkspace()
    return (
        <ul className="flex flex-col">
            {rows.map(([file = '', ...rest], i) => {
                const path = /`([^`]+)`/.exec(file)?.[1]
                const serves = rest.length > 1 ? (rest.pop() ?? '') : ''
                return (
                    <li key={i} className="grid gap-x-16 gap-y-4 border-b border-border py-8 last:border-0 sm:grid-cols-[minmax(0,5fr)_minmax(0,7fr)_minmax(0,4fr)]">
                        {path ? (
                            <button type="button" title={path} onClick={() => useProjects.getState().show(scope, path)} className="self-start rounded-xs text-left type-mono-sm wrap-anywhere text-fg hover:underline">
                                {path}
                            </button>
                        ) : (
                            <span className="type-mono-sm text-fg">{file}</span>
                        )}
                        <Markdown size="document">{rest.join(' | ')}</Markdown>
                        <span className="flex flex-wrap content-start gap-4 sm:justify-end">
                            {(serves.match(IDS) ?? []).map((id) => (
                                <RequirementTag key={id} spec={spec.path} id={id} />
                            ))}
                        </span>
                    </li>
                )
            })}
        </ul>
    )
}

/** What could bring the design down, what it does about it, and the decision that rests on. */
function Concerns({ spec, rows }: { spec: ProjectSpec; rows: string[][] }) {
    return (
        <ul className="flex flex-col">
            {rows.map(([concern = '', answer = '', rests = ''], i) => (
                <li key={i} className="grid grid-cols-[96px_minmax(0,1fr)_auto] items-start gap-x-12 py-6">
                    <span className="type-ui-para text-fg">{concern}</span>
                    <Markdown size="document">{answer}</Markdown>
                    <span className="flex flex-wrap gap-4">
                        {(rests.match(IDS) ?? []).map((id) => (
                            <RequirementTag key={id} spec={spec.path} id={id} />
                        ))}
                    </span>
                </li>
            ))}
        </ul>
    )
}

/** What a check's standing rests on, without the command that is written right above it. */
function whyOf({ why, check }: { why: string; check?: { text: string } | null }) {
    const own = check && `\`${check.text}\` `
    const words = (own && why.startsWith(own) ? why.slice(own.length) : why).replaceAll('`', '')
    return words.charAt(0).toUpperCase() + words.slice(1)
}

/** How each scenario and decision is proven, and whether it is now. */
function Checks({ spec }: { spec: ProjectSpec }) {
    const decisions = spec.decisions.map((d) => ({ id: d.id, ...d.proof }))
    const points = [...spec.requirements.flatMap((r) => (r.scenarios.length ? r.scenarios : [r])), ...decisions].filter((p) => p.check)
    return (
        <ul className="flex flex-col">
            {points.map((p) => (
                <li key={p.id} data-requirement={p.id} className="grid grid-cols-[14px_auto_minmax(0,1fr)] items-start gap-x-10 gap-y-2 py-8">
                    <RequirementIcon status={p.status} className="mt-2" />
                    <span className="flex min-w-64">
                        <RequirementTag spec={spec.path} id={p.id} />
                    </span>
                    <div className="flex min-w-0 flex-col gap-2">
                        <span className="sr-only">{requirementWords(p.status)}: </span>
                        <span className={p.check?.command ? 'type-code wrap-anywhere text-soft' : 'type-ui-para text-fg'}>{p.check?.text}</span>
                        <span className="type-small-para text-faint">{whyOf(p)}</span>
                    </div>
                </li>
            ))}
        </ul>
    )
}

export function Tasks({ spec, tasks, brief }: { spec: ProjectSpec; tasks: SpecTask[]; /** In the panel, with little room. */ brief?: boolean }) {
    const next = spec.agreed ? spec.tasks.find((t) => !t.done)?.id : undefined
    return (
        <ul className="flex flex-col">
            {tasks.map((t) => (
                <li key={t.id} className="flex items-start gap-10 py-6">
                    <Icon name={t.done ? 'circle-check' : 'square'} size={14} tone={t.done ? 'muted' : 'faint'} className="mt-2" />
                    <span className={`min-w-0 flex-1 type-ui-para ${t.done ? 'text-muted' : t.id === next || !brief ? 'text-fg' : 'text-soft'}`}>
                        <span className="sr-only">{t.done ? 'Done: ' : 'To do: '}</span>
                        {!brief && <span className="mr-8 type-mono-xs text-faint">{t.id}</span>}
                        {t.text.split('`').map((part, i) => (i % 2 ? <code key={i} className="type-code wrap-anywhere">{part}</code> : part))}
                    </span>
                    {!brief && t.parallel && <span className="mt-2 shrink-0 type-mono-xs text-faint">parallel</span>}
                    {t.requirement && <RequirementTag spec={spec.path} id={t.requirement} />}
                </li>
            ))}
        </ul>
    )
}
