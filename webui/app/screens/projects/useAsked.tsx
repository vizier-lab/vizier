import { ApprovalBody, ApprovalCard, SettingsBody, SettingsCard, type ApprovalAnswer, type IconName } from '@vizier/design'
import { useState, type ReactNode } from 'react'
import type { QuestionAnswerPayload, QuestionRefusal, QuestionSetEntry } from '../../api/frames'
import { QuestionCard } from '../../components/questions/QuestionCard'
import { approvalTitle } from '../../lib/projects'
import { projectHost, useProjects } from '../../stores/projects'
import { toast } from '../../stores/toasts'
import { useWorkspace } from './workspace'

const STARTER = `${JSON.stringify({ permissions: { preset: 'auto' } }, null, 2)}\n`

/** One thing that waits for the person. */
export type Asked = {
    id: string
    icon: IconName
    title: string
    /** For the dock over Review and Browser, which says the title itself. */
    body: ReactNode
    /** For the conversation. A question set has its card there already, in the turn that asked. */
    card?: ReactNode
}

type Questions = { sets: QuestionSetEntry[]; refusals: Record<string, QuestionRefusal>; answer: (answer: QuestionAnswerPayload) => void }

const SAID: Record<ApprovalAnswer, string> = { once: 'Allowed once', always: 'Always allowed', deny: 'Not allowed' }

/**
 * Everything that waits for the person in this conversation. What the agent stands still for comes first;
 * the project's settings hold nothing up, so they are last. `onAnswered` is told what was answered.
 */
export function useAsked({ sets, refusals, answer }: Questions, onAnswered: (words: string) => void): Asked[] {
    const { scope, workspace } = useWorkspace()
    const [busy, setBusy] = useState<Record<string, ApprovalAnswer>>({})
    const settings = useSettingsAsked(onAnswered)

    const allow = async (id: string, target: string, given: ApprovalAnswer) => {
        setBusy((all) => ({ ...all, [id]: given }))
        try {
            await (await projectHost()).answer(scope, id, given)
            onAnswered(`${SAID[given]}: ${target}`)
        } catch (e) {
            toast.error('Your answer did not arrive', e instanceof Error ? e.message : undefined)
        } finally {
            setBusy(({ [id]: _done, ...rest }) => rest)
        }
    }
    const given = (payload: QuestionAnswerPayload) => {
        answer(payload)
        onAnswered(payload.declined ? 'Questions dismissed' : 'Questions answered')
    }

    return [
        ...workspace.approvals.map((a): Asked => {
            const title = approvalTitle(a)
            const about = { target: a.target, intent: a.intent, reason: a.reason, rule: a.rule, busy: busy[a.id], onAnswer: (to: ApprovalAnswer) => void allow(a.id, a.target, to) }
            return { id: a.id, icon: 'shield-question', title, body: <ApprovalBody docked {...about} />, card: <ApprovalCard key={a.id} title={title} {...about} /> }
        }),
        ...sets.map(
            (set): Asked => ({
                id: set.set_id,
                icon: 'question',
                title: set.title ?? (set.questions.length === 1 ? 'A question for you' : 'Questions for you'),
                body: <QuestionCard bare set={set} refusal={refusals[set.set_id]} onSubmit={given} onDecline={() => given({ set_id: set.set_id, answers: [], declined: true })} />,
            })
        ),
        ...(settings ? [settings] : []),
    ]
}

/** The project's settings ask for more than the person accepted, or can't be used. */
function useSettingsAsked(onAnswered: (words: string) => void): Asked | null {
    const { scope, workspace } = useWorkspace()
    const [busy, setBusy] = useState(false)
    const change = workspace.state?.settings
    if (!change) return null

    const act = async (work: () => Promise<unknown>, done: string) => {
        setBusy(true)
        try {
            await work()
            onAnswered(done)
        } catch (e) {
            toast.error('Not accepted', e instanceof Error ? e.message : undefined)
            void useProjects.getState().refresh(scope)
        } finally {
            setBusy(false)
        }
    }
    const missing = !!change.problem && !change.sha256 && !workspace.state?.changed.some((f) => f.path === change.file)
    const review = () => useProjects.getState().show(scope, change.file, change.problem ? undefined : { mode: 'diff' })
    const title = !change.problem ? `${change.file} changed` : missing ? `No ${change.file}` : `${change.file} can’t be used`
    const about = change.problem
        ? {
              onReview: missing ? undefined : review,
              onAccept: missing ? () => void act(async () => (await projectHost()).save(scope, change.file, STARTER, ''), `Created ${change.file}`) : undefined,
              acceptLabel: 'Create it with Auto',
              children: missing ? `${change.problem} With Auto, a second model checks each command against what you asked for, and asks you only when it can’t tell. It can be wrong, and it is not a sandbox.` : change.problem,
          }
        : {
              changes: change.widens,
              onReview: review,
              onAccept: () => void act(async () => (await projectHost()).acceptSettings(scope, change.sha256), 'Settings accepted'),
              children: 'The old rules hold until you accept. A command you allow can still write outside the folder.',
          }
    // Another version of the file is another thing to accept.
    return { id: `settings:${change.sha256}`, icon: 'sliders', title, body: <SettingsBody busy={busy} {...about} />, card: <SettingsCard key="settings" title={title} busy={busy} {...about} /> }
}
