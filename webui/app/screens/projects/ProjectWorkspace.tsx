import { ActivityStrip, AnswerDock } from '@vizier/design'
import { useEffect, useMemo, useState } from 'react'
import { emptyTopic } from '../../lib/frames'
import { replyText } from '../../lib/messages'
import {
    activityOf,
    isGone,
    lastReplyAt,
    projectChannel,
    shownActivity,
    unreadSince,
    type Project,
    type Scope,
} from '../../lib/projects'
import type { ProjectMention, Reference } from '../../lib/references'
import { toolRowLabel } from '../../lib/toolIcons'
import { groupHistory, latestIntent, openTurn, turnEvents } from '../../lib/trail'
import { topicKey } from '../../stores/connection'
import { offerProjectTools } from '../../lib/clientTools/project'
import { projectHost, useProjects } from '../../stores/projects'
import { toast } from '../../stores/toasts'
import { useAgents } from '../../stores/agents'
import { useTurns } from '../../stores/turns'
import { ChatView } from '../chat/ChatView'
import type { ComposerMentions } from '../chat/Composer'
import { ConnectionBanner } from '../shared/ConnectionBanner'
import { ProjectReferencesContext } from '../shared/references'
import { ProjectBrowserTab } from './ProjectBrowserTab'
import { ProjectSidePanel } from './ProjectSidePanel'
import { ReviewSurface } from './review/ReviewSurface'
import { useAsked } from './useAsked'
import { baseName, useWorkspace, WorkspaceContext } from './workspace'
import { WorkspaceHeader } from './WorkspaceHeader'

const EMPTY = emptyTopic()

const SHORTCUTS = [
    { name: 'specify', description: 'Write down what must be true before building it', source: 'built-in' },
    { name: 'clarify', description: 'Ask what a spec leaves open, before it is planned', source: 'built-in' },
    { name: 'plan', description: 'Plan how a spec will be built', source: 'built-in' },
    { name: 'tasks', description: 'Break a plan into tasks', source: 'built-in' },
    { name: 'verify', description: 'Compare what was built with the spec', source: 'built-in' },
]

type Props = {
    project: Project
    topicId: string
    /** The branch a conversation that has not started yet works on. */
    branch?: string
    onNavigate: (topicId: string) => void
}

/** A project's conversation: the ordinary chat, with the files, the spec and a preview a tab away. */
export function ProjectWorkspace({ project, topicId, branch, onNavigate }: Props) {
    const agentId = project.agent_id
    const agentName = useAgents((s) => s.agents.find((a) => a.agent_id === agentId)?.name ?? agentId)
    const scope = useMemo<Scope>(() => ({ agentId, projectId: project.id, topicId }), [agentId, project.id, topicId])
    const here = useMemo(() => ({ scope, agentName }), [scope, agentName])
    const [ready, setReady] = useState<string | null>(null)

    // It has a place to work before anything is read or said in it.
    useEffect(() => {
        let alive = true
        let stop = () => {}
        projectHost()
            .then((host) => host.startSession(scope.projectId, scope.topicId, branch))
            .then(
                () => {
                    if (!alive) return
                    const unwatch = useProjects.getState().watch(scope)
                    const tools = offerProjectTools(scope)
                    stop = () => {
                        unwatch()
                        tools.stop()
                    }
                    // The first message already comes with the project's tools.
                    void tools.offered.then(() => alive && setReady(scope.topicId))
                },
                (e: unknown) => alive && toast.error("Couldn't open the conversation in this project", e instanceof Error ? e.message : undefined)
            )
        return () => {
            alive = false
            stop()
        }
    }, [scope, branch])

    return (
        <WorkspaceContext.Provider value={here}>
            <Workspace project={project} onNavigate={onNavigate} ready={ready === topicId} />
        </WorkspaceContext.Provider>
    )
}

/** The first line of a reply, as plain words. */
const firstLine = (text: string) =>
    text
        .replace(/[*#`>]+/g, '')
        .split('\n')
        .map((l) => l.trim())
        .find(Boolean) ?? 'Replied'

function Workspace({ project, onNavigate, ready }: { project: Project; onNavigate: (topicId: string) => void; ready: boolean }) {
    const { scope, agentName, view, workspace } = useWorkspace()
    const { agentId, topicId } = scope
    const { view: change, show } = useProjects.getState()
    const { entries, phase, label, refusals } = useTurns((s) => s.topics[topicKey(agentId, topicId)]) ?? EMPTY
    const projectSkills = useProjects((s) => s.skills[scope.projectId])
    const inChat = view.main === 'chat'

    // Replies that arrive while the chat is on screen are seen.
    const newest = useMemo(() => lastReplyAt(entries), [entries])
    useEffect(() => {
        if (inChat && newest && newest !== view.leftAt) change(scope, { leftAt: newest })
    }, [inChat, newest, view.leftAt, scope, change])
    const unread = inChat ? 0 : unreadSince(entries, view.leftAt)

    const pending = useMemo(() => entries.flatMap(({ content }) => (content.QuestionSet?.state === 'pending' ? [content.QuestionSet] : [])), [entries])
    // What was just answered is said once its card is gone, until something else happens.
    const [answered, setAnswered] = useState<{ id: string; words: string } | null>(null)
    const asked = useAsked({ sets: pending, refusals, answer: (given) => useTurns.getState().answerQuestions(agentId, topicId, given) }, (words) => setAnswered({ id: String(Date.now()), words }))
    useEffect(() => {
        if (inChat) setAnswered(null)
    }, [inChat])
    const cards = asked.filter((a) => a.card)
    const [next] = asked
    const greets = inChat && entries.length === 0 && cards.length === 1 && workspace.approvals.length === 0
    const [small, setSmall] = useState<string | null>(null)

    const [dismissed, setDismissed] = useState<string | null>(null)
    const activity = useMemo(() => {
        if (inChat) return null
        const turn = phase === 'idle' ? undefined : openTurn(groupHistory(entries))
        const step = (turn && latestIntent(turnEvents(turn))) ?? (label ? toolRowLabel(label, {}) : 'Thinking')
        const reply = unread > 0 ? [...entries].reverse().find((e) => e.content.Response) : undefined
        return activityOf({
            answered,
            working: phase === 'idle' ? null : { id: turn?.request?.uid ?? 'now', step },
            finished: reply?.content.Response ? { id: reply.uid ?? '', words: firstLine(replyText(reply.content.Response.content) ?? '') } : null,
        })
    }, [inChat, entries, phase, label, unread, answered])
    const strip = shownActivity(activity, dismissed)

    const changed = workspace.state?.changed
    const references = useMemo(
        () => ({
            open: (r: Reference) => {
                if (r.kind === 'artifact') show(scope, r.path, { lines: r.lines })
                else if (r.kind === 'path') show(scope, r.path)
                else if (r.kind === 'page') change(scope, { main: 'browser', page: r.page })
                else if (r.kind === 'folder')
                    change(scope, (v) => ({ side: 'files', changedOnly: false, folders: [...new Set([...v.folders, ...r.path.split('/').map((_, i, all) => all.slice(0, i + 1).join('/'))])] }))
                else if (r.kind === 'run') {
                    change(scope, { side: 'terminal' })
                    requestAnimationFrame(() => document.querySelector(`[data-run="${CSS.escape(r.run)}"]`)?.scrollIntoView({ block: 'nearest' }))
                }
            },
            gone: (r: Reference) => isGone(r, changed ?? []),
        }),
        [scope, changed, change, show]
    )

    const { runs } = workspace
    const mentions = useMemo<ComposerMentions>(
        () => ({
            search: async (query) => {
                const q = query.toLowerCase()
                const ran = runs.filter((r) => r.command.toLowerCase().includes(q)).slice(-5).reverse()
                const found = await (await projectHost()).suggest(scope, query)
                return [...found, ...ran.map((r): ProjectMention => ({ kind: 'run', run: r.id, command: r.command }))]
            },
            note: (m) => {
                const run = m.kind === 'run' ? runs.find((r) => r.id === m.run) : undefined
                return run && (run.state === 'done' ? `exit ${run.exit_code}` : run.state)
            },
        }),
        [scope, runs]
    )
    const skills = useMemo(() => [...SHORTCUTS, ...(projectSkills ?? []).map((s) => ({ ...s, source: 'project' }))], [projectSkills])

    const about = view.main === 'review' ? view.review.active : null
    const goToChat = () => change(scope, { main: 'chat' })
    return (
        <ProjectReferencesContext.Provider value={references}>
            <ChatView
                agentId={agentId}
                channel={projectChannel(scope.projectId)}
                topicId={topicId}
                onNavigate={onNavigate}
                onDeleted={(topic) =>
                    void projectHost()
                        .then((host) => host.endSession(scope.projectId, topic))
                        .then(() => useProjects.getState().refreshSessions(scope.projectId))
                }
                header={(chat) => <WorkspaceHeader project={project} chat={chat} unread={unread} onNavigate={onNavigate} />}
                chrome={{
                    unshareable: true,
                    // The settings hold nothing up, so a conversation that has not begun still opens with its greeting.
                    greetingAction: greets ? <div className="mt-12 w-full max-w-560 text-left">{cards[0].card}</div> : undefined,
                    greetingMeta: workspace.state?.branch ? `${project.name} · ${workspace.state.branch}` : project.name,
                    placeholder: about ? `Message ${agentName} about ${baseName(about)}` : undefined,
                    disabledReason: workspace.error ?? (ready ? undefined : 'Opening the project…'),
                    below: <ConnectionBanner />,
                    surface: view.main === 'review' ? <ReviewSurface /> : view.main === 'browser' ? <ProjectBrowserTab key={topicId} /> : undefined,
                    tail: inChat && !greets && cards.length > 0 ? cards.map((a) => a.card) : undefined,
                    note: inChat ? undefined : next ? (
                        <AnswerDock id={next.id} icon={next.icon} title={next.title} count={asked.length} small={small === next.id} onSmallChange={(on) => setSmall(on ? next.id : null)} onView={goToChat}>
                            {next.body}
                        </AnswerDock>
                    ) : strip && (
                        <ActivityStrip state={strip.state} onDismiss={() => setDismissed(strip.key)} onView={goToChat}>
                            {strip.words}
                        </ActivityStrip>
                    ),
                    skills,
                    mentions,
                }}
            />
            <ProjectSidePanel />
        </ProjectReferencesContext.Provider>
    )
}
