import { Button, DecisionRow, MockupActions, RequirementIcon, SettleCard } from '@vizier/design'
import { useState } from 'react'
import { decisionState, openDecisions, type ProjectSpec, type SpecDecision } from '../../../lib/projects'
import { projectHost, useProjects } from '../../../stores/projects'
import { Markdown } from '../../shared/Markdown'
import { useWorkspace } from '../workspace'
import { RequirementTag } from './StructuredDocument'
import { answerNote, useAnswer } from './useAnswer'

/** What the plan can't go on without: the decisions nobody approved, and the ones that turned out wrong. */
export function SettleDecisions({ spec, path }: { spec: ProjectSpec; path: string }) {
    const { scope } = useWorkspace()
    const open = openDecisions(spec)
    if (!open.length) return null
    const failed = open.some((d) => decisionState(d) === 'failed')
    const things = open.length === 1 ? '1 decision to settle' : `${open.length} decisions to settle`
    return (
        <SettleCard
            data-heading="settle"
            failed={failed}
            title={failed ? 'A decision this plan rests on didn’t hold' : spec.tasks.length ? things : `${things} before tasks are written`}
            items={open.map((d) => ({
                key: d.id,
                tag: d.id,
                text: decisionState(d) === 'failed' ? `${d.title}. ${d.proof.why.replaceAll('`', '')}` : d.title,
                action: d.state === 'asked' ? <span className="type-small text-muted">Changes asked for</span> : <Button size="sm" onClick={() => useProjects.getState().show(scope, path, { requirement: d.id })}>Look</Button>,
            }))}
        />
    )
}

export function Decisions({ spec, path, open, onOpenChange }: { spec: ProjectSpec; path: string; open: string | null; onOpenChange: (id: string | null) => void }) {
    return (
        <>
            <p className="type-ui-para text-muted">The spec rests on these, or they’re hard to change later.</p>
            <div>
                {spec.decisions.map((d) => (
                    <Decision key={d.id} spec={spec} path={path} decision={d} open={open === d.id} onOpenChange={(now) => onOpenChange(now ? d.id : null)} />
                ))}
            </div>
        </>
    )
}

function Decision({ spec, path, decision: d, open, onOpenChange }: { spec: ProjectSpec; path: string; decision: SpecDecision; open: boolean; onOpenChange: (open: boolean) => void }) {
    const { scope } = useWorkspace()
    const { busy, approve, ask, change, form } = useAnswer({
        name: d.title,
        tellAgent: (words) => `Change decision ${d.id}, “${d.title}”, in ${path}, and what rests on it: ${words}`,
        record: async (words) => (await projectHost()).answerDecision(scope, spec.path, d, words),
    })
    const state = decisionState(d)
    const answerable = state === 'waiting' || state === 'failed'
    return (
        <DecisionRow
            id={d.id}
            title={d.title}
            state={state}
            note={state === 'failed' ? undefined : answerNote(d)}
            options={d.options}
            onChoose={answerable ? (name) => change(`Use “${name}” instead.`) : undefined}
            facts={[
                { label: 'Why', text: d.why && <Markdown size="document">{d.why}</Markdown> },
                { label: 'Serves', text: d.serves.length > 0 && <span className="flex flex-wrap gap-4">{d.serves.map((id) => <RequirementTag key={id} spec={spec.path} id={id} />)}</span> },
                { label: 'Costs us', text: d.cost && <Markdown size="document">{d.cost}</Markdown> },
                { label: 'To undo', text: d.undo && <Markdown size="document">{d.undo}</Markdown> },
                { label: 'Wrong if', text: (d.wrong || d.proof.check) && <WrongIf spec={spec} decision={d} /> },
            ]}
            open={open}
            onOpenChange={onOpenChange}
            action={
                form ||
                (state !== 'approved' && (
                    <div className="flex justify-end gap-8">
                        {state === 'failed' ? (
                            <Button size="sm" onClick={ask}>
                                Tell the agent what to do
                            </Button>
                        ) : (
                            <MockupActions state={d.state} busy={busy} onApprove={approve} onAskForChanges={ask} />
                        )}
                    </div>
                ))
            }
        >
            {d.text && <Markdown size="document">{d.text}</Markdown>}
            {state === 'asked' && d.note && <p className="type-small-para text-muted">You asked: “{d.note}” The agent changes the plan, and then it’s here for you again.</p>}
        </DecisionRow>
    )
}

/** What would show it is wrong, and whether anyone has looked. */
function WrongIf({ spec, decision: { wrong, proof } }: { spec: ProjectSpec; decision: SpecDecision }) {
    // Files that changed say to look again, and not that it is wrong.
    const status = proof.status === 'broken' && !proof.failed ? 'agreed' : proof.status
    return (
        <div className="flex flex-col gap-4">
            <Markdown size="document">{wrong}</Markdown>
            <p className={`flex items-start gap-8 type-small-para ${proof.failed ? 'text-failed-text' : 'text-faint'}`}>
                <RequirementIcon status={status === 'draft' ? 'agreed' : status} className="mt-2" />
                {!proof.check ? 'No check looks for that.' : spec.agreed && proof.status === 'agreed' ? 'Not tried yet.' : proof.why.replaceAll('`', '')}
            </p>
        </div>
    )
}
