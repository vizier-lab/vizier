import { DecisionIcon, EmptyState, Icon, MockupIcon, OutlineLabel, OutlineLine, OutlineNext, OutlineSection, PresetMenu, ProjectFacts, RequirementIcon } from '@vizier/design'
import { useState } from 'react'
import { decisionState, openDecisions, presetOptions, provenOf, specFor, splitHeading, type Requirement, type SpecDocument, type SpecMockup } from '../../lib/projects'
import { read, write } from '../../lib/remember'
import { projectHost, useProjects } from '../../stores/projects'
import { toast } from '../../stores/toasts'
import { SpecPicker } from './SpecPicker'
import { doneOf, Tasks } from './review/StructuredDocument'
import { useSpec } from './useSpec'
import { useShowFromPanel, useWorkspace } from './workspace'

/** What is unfolded, as it was left in this project. */
function useFolds(projectId: string) {
    const key = `vizier.projects.outline.${projectId}`
    const [folds, setFolds] = useState<Record<string, boolean>>(() => read(key, {}))
    const fold = (id: string, open: boolean) =>
        setFolds((now) => {
            const next = { ...now, [id]: open }
            write(key, next)
            return next
        })
    return [folds, fold] as const
}

/** What steers the agent in this project, and the spec this conversation works on, with every document beside it to go to. Without one, that is said and nothing is asked. */
export function SpecSideTab() {
    const { scope, agentName, view, workspace } = useWorkspace()
    const { specs } = workspace
    const path = view.spec && specs.includes(view.spec) ? view.spec : specFor(specs, workspace.state?.branch)
    const { value: spec } = useSpec(path)
    const { view: change, openPage } = useProjects.getState()
    const show = useShowFromPanel()
    const [folds, fold] = useFolds(scope.projectId)

    if (!workspace.state) return null
    const { preset, presets, settings, instructions } = workspace.state
    const choose = (next: string) =>
        void projectHost()
            .then((host) => host.choosePreset(scope, next))
            .catch((e: unknown) => toast.error('That was not changed', e instanceof Error ? e.message : undefined))
    const facts = (
        <ProjectFacts
            lead={<PresetMenu label={`What ${agentName} may do here`} value={preset} warn={!!settings} options={presetOptions(presets)} onChoose={choose} onOpenSettings={() => show(scope, '.vizier/settings.json')} />}
            facts={instructions.map((file) => ({ key: file, label: file, title: `Instructions: ${file}`, onSelect: () => show(scope, file) }))}
        />
    )
    if (!path)
        return (
            <>
                {facts}
                <EmptyState
                    icon="list-checks"
                    className="my-auto"
                    title="No spec here"
                    message="Small changes don’t need one. For something larger, type /specify in your message and say what must be true."
                />
            </>
        )
    const picker = (
        <>
            {facts}
            <SpecPicker specs={specs} value={path} onChange={(next) => change(scope, { spec: next })} />
        </>
    )
    if (!spec) return picker

    const active = view.main === 'review' ? view.review.active : null
    /** `inside` are the documents folded in it: closed, it stands for them too. */
    const section = (label: string, documents: string[], unfolded = false, inside: string[] = []) => ({
        label,
        current: !!active && (documents.includes(active) || (!(folds[label] ?? unfolded) && inside.includes(active))),
        open: folds[label] ?? unfolded,
        onOpenChange: (open: boolean) => fold(label, open),
        onSelect: () => {
            fold(label, true)
            if (documents[0]) show(scope, documents[0])
        },
    })
    const requirement = (r: Requirement) => (
        <OutlineLine key={r.id} icon={<RequirementIcon status={r.status} />} tag={r.id} onSelect={() => show(scope, path, { requirement: r.id })}>
            {r.text}
        </OutlineLine>
    )
    const criteria = spec.requirements.filter((r) => r.id.startsWith('SC-'))
    const loose = spec.requirements.filter((r) => !r.story && !criteria.includes(r))
    const of = (kind: SpecDocument['kind']) => spec.documents.filter((d) => d.kind === kind)
    const headings = (d: SpecDocument) =>
        d.outline.map((heading) => {
            const { id, words } = splitHeading(heading)
            return (
                <OutlineLine key={heading} tag={id} onSelect={() => show(scope, d.path, { heading })}>
                    {words}
                </OutlineLine>
            )
        })
    const [plan] = of('plan')
    const [research] = of('research')
    const [tasks] = of('tasks')
    const contracts = of('contract')
    const proven = provenOf(spec)
    const waiting = spec.to_settle.length
    // The one that waits for an answer first.
    const mockups = [...spec.mockups].sort((a, b) => Number(b.state === 'waiting') - Number(a.state === 'waiting'))
    const openMockup = (m: SpecMockup) => (m.path ? show(scope, m.path) : openPage(scope, m.target))
    const groups = [...new Set(spec.tasks.map((t) => t.group ?? ''))].map((name) => ({ name, tasks: spec.tasks.filter((t) => (t.group ?? '') === name) }))
    const current = groups.find((g) => g.tasks.some((t) => !t.done))?.name
    const unsettled = openDecisions(spec).length
    const failed = spec.decisions.some((d) => decisionState(d) === 'failed')
    // What planning wrote beside the plan is part of that step.
    const found = (
        <>
            {research && (
                <OutlineSection {...section('Research', [research.path])} meta={research.outline.length || undefined}>
                    {headings(research)}
                </OutlineSection>
            )}
            {contracts.length > 0 && (
                <OutlineSection {...section('Contracts', contracts.map((c) => c.path))} meta={contracts.length}>
                    {contracts.map((c) => (
                        <OutlineLine key={c.path} current={c.path === active} onSelect={() => show(scope, c.path)}>
                            {c.title}
                        </OutlineLine>
                    ))}
                </OutlineSection>
            )}
        </>
    )
    const inPlan = [research, ...contracts].flatMap((d) => d?.path ?? [])

    return (
        <>
            {picker}
            <nav aria-label="Spec documents" className="-mx-8 flex flex-col gap-2">
                <OutlineSection {...section('Spec', [path], true, mockups.flatMap((m) => m.path ?? []))} meta={waiting ? <span className="text-retrying">{waiting} to settle</span> : spec.agreed && proven.total ? `${proven.done}/${proven.total} proven` : 'Draft'}>
                    {spec.stories.map((story) => (
                        <div key={story.id}>
                            <OutlineLabel>{story.title}</OutlineLabel>
                            {spec.requirements.filter((r) => r.story === story.id).map(requirement)}
                        </div>
                    ))}
                    {loose.map(requirement)}
                    {criteria.length > 0 && <OutlineLabel>Success criteria</OutlineLabel>}
                    {criteria.map(requirement)}
                    {spec.sections.map((s) => (
                        <OutlineLine key={s.heading} onSelect={() => show(scope, path, { heading: s.heading })}>
                            {s.heading}
                        </OutlineLine>
                    ))}
                    {mockups.length > 0 && (
                        <OutlineSection
                            {...section('Mockups', mockups.flatMap((m) => m.path ?? []), true)}
                            onSelect={() => {
                                fold('Mockups', true)
                                openMockup(mockups[0])
                            }}
                            meta={`${mockups.filter((m) => m.state === 'approved').length}/${mockups.length} approved`}
                        >
                            {spec.mockups.map((m) => (
                                <OutlineLine key={m.target} icon={<MockupIcon state={m.state} />} tag={m.story} current={!!m.path && m.path === active} onSelect={() => openMockup(m)}>
                                    {m.name}
                                </OutlineLine>
                            ))}
                        </OutlineSection>
                    )}
                </OutlineSection>
                {plan ? (
                    <OutlineSection {...section('Plan', [plan.path], unsettled > 0, inPlan)} meta={unsettled ? <span className={failed ? 'text-failed-text' : 'text-retrying'}>{unsettled} to settle</span> : spec.decisions.length ? 'Approved' : undefined}>
                        {plan.outline.map((heading) =>
                            heading.toLowerCase() === 'key decisions' && spec.decisions.length ? (
                                <div key={heading}>
                                    <OutlineLabel>{heading}</OutlineLabel>
                                    {spec.decisions.map((d) => (
                                        <OutlineLine key={d.id} icon={<DecisionIcon state={decisionState(d)} />} tag={d.id} onSelect={() => show(scope, plan.path, { requirement: d.id })}>
                                            {d.title}
                                        </OutlineLine>
                                    ))}
                                </div>
                            ) : (
                                <OutlineLine key={heading} onSelect={() => show(scope, plan.path, { heading })}>
                                    {heading}
                                </OutlineLine>
                            )
                        )}
                        {found}
                    </OutlineSection>
                ) : (
                    <>
                        <OutlineNext label="Plan" meta={spec.agreed ? 'Not written yet' : 'Waits for the spec'} />
                        {found}
                    </>
                )}
                {tasks ? (
                    <OutlineSection {...section('Tasks', [tasks.path], true)} meta={spec.tasks.length ? doneOf(spec.tasks) : undefined}>
                        {groups.map((g) => {
                            const key = `Tasks/${g.name}`
                            const open = !g.name || (folds[key] ?? g.name === current)
                            const { id, words } = splitHeading(g.name)
                            return (
                                <div key={g.name}>
                                    {g.name && (
                                        <OutlineLine icon={<Icon name={open ? 'chevron-down' : 'chevron-right'} size={14} tone="faint" />} tag={id} meta={doneOf(g.tasks)} expanded={open} onSelect={() => fold(key, !open)}>
                                            {words}
                                        </OutlineLine>
                                    )}
                                    {open && (
                                        <div className="px-8 pb-4">
                                            <Tasks spec={spec} tasks={g.tasks} brief />
                                        </div>
                                    )}
                                </div>
                            )
                        })}
                    </OutlineSection>
                ) : (
                    <OutlineNext label="Tasks" meta={plan && !unsettled ? 'Not written yet' : 'Waits for the plan'} />
                )}
            </nav>
        </>
    )
}
