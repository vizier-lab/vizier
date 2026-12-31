import { MenuItem, MoreMenu, ProjectTree, type ProjectTreeItem } from '@vizier/design'
import { useEffect, useMemo } from 'react'
import { useLocation, useNavigate } from 'react-router'
import { newTopicId } from '../../lib/newTopic'
import { unreadAt } from '../../lib/notifications'
import { projectHref, type Project } from '../../lib/projects'
import { topicKey } from '../../stores/connection'
import { useNotifications } from '../../stores/notifications'
import { useAgentProjects, useProjects } from '../../stores/projects'
import { toast } from '../../stores/toasts'
import { useTurns } from '../../stores/turns'

/** The agent's open projects, above its sessions. Nothing at all until one is opened. */
export function ProjectSidebar({ agentId }: { agentId: string }) {
    const navigate = useNavigate()
    const { pathname } = useLocation()
    const projects = useAgentProjects(agentId)
    const sessions = useProjects((s) => s.sessions)
    const states = useProjects((s) => s.states)
    const workspaces = useProjects((s) => s.workspaces)
    const expanded = useProjects((s) => s.expanded)
    const { load, toggle, close, show, askToOpen } = useProjects.getState()
    const turns = useTurns((s) => s.topics)
    const chats = useNotifications((s) => s.chats)
    // A conversation made or named elsewhere.
    const stale = useNotifications((s) => s.staleTick)

    useEffect(() => void load(agentId).catch(() => {}), [agentId, load, stale])

    // A conversation gets its name with its first reply.
    const here = projects.find((p) => pathname.startsWith(projectHref(agentId, p.id)))
    const topicHere = here && decodeURIComponent(pathname.split('/')[4] ?? '')
    const titleHere = topicHere ? turns[topicKey(agentId, topicHere)]?.title : undefined
    const hereId = here?.id
    useEffect(() => {
        if (hereId) void useProjects.getState().refreshSessions(hereId).catch(() => {})
    }, [hereId, titleHere, topicHere])

    // A pill opens its file in the conversation on screen, else in the project's newest.
    const openIn = (project: Project, path: string) => {
        const topicId = (here?.id === project.id && topicHere) || sessions[project.id]?.[0]?.topic_id || newTopicId()
        show({ agentId, projectId: project.id, topicId }, path)
        navigate(projectHref(agentId, project.id, topicId))
    }

    const items = useMemo(
        () =>
            projects.map((p): ProjectTreeItem => {
                const list = sessions[p.id] ?? []
                const state = (here?.id === p.id && workspaces[`${p.id}/${topicHere}`]?.state) || states[p.id]
                const names = [...new Set([...list.map((s) => s.branch ?? ''), p.branch ?? ''])]
                return {
                    id: p.id,
                    name: p.name,
                    folder: p.folder,
                    branch: p.branch ?? undefined,
                    facts: state && [
                        { key: 'preset', label: state.preset, title: `Allowed here: ${state.preset}`, warn: !!state.settings, onSelect: () => openIn(p, '.vizier/settings.json') },
                        ...state.instructions.map((path) => ({ key: path, label: path, title: `Instructions: ${path}`, onSelect: () => openIn(p, path) })),
                    ],
                    branches: names.map((name) => ({
                        name: name || 'No branch',
                        worktree: list.some((s) => s.branch === name && s.worktree),
                        sessions: list
                            .filter((s) => (s.branch ?? '') === name)
                            .map((s) => {
                                const href = projectHref(agentId, p.id, s.topic_id)
                                return {
                                    key: s.topic_id,
                                    title: s.title && s.title !== 'Untitled' && s.title !== s.topic_id ? s.title : 'New conversation',
                                    href,
                                    active: here?.id === p.id && topicHere === s.topic_id,
                                    live: (turns[topicKey(agentId, s.topic_id)]?.phase ?? 'idle') !== 'idle',
                                    unread: unreadAt(chats, href),
                                    status: s.status,
                                    fact: s.proven?.total ? `${s.proven.done}/${s.proven.total}` : undefined,
                                }
                            }),
                    })),
                    menu: (
                        <MoreMenu size="sm" label={`More for ${p.name}`}>
                            <MenuItem
                                icon="close"
                                label="Close project"
                                onClick={() =>
                                    void close(p).then(
                                        () => {
                                            toast.success(`${p.name} is closed`, 'Its folder is untouched.')
                                            if (here?.id === p.id) navigate(`/${agentId}/chat`)
                                        },
                                        (e: unknown) => toast.error("Couldn't close the project", e instanceof Error ? e.message : undefined)
                                    )
                                }
                            />
                        </MoreMenu>
                    ),
                }
            }),
        [projects, sessions, states, workspaces, turns, chats, here?.id, topicHere, agentId] // eslint-disable-line react-hooks/exhaustive-deps
    )
    if (!projects.length) return null

    const start = (projectId: string, branch: string) => {
        // One that nothing was said in yet is as good as new.
        const unused = sessions[projectId]?.find((s) => s.branch === branch && !s.title)
        navigate(projectHref(agentId, projectId, unused?.topic_id ?? newTopicId()), { state: { branch } })
    }
    return <ProjectTree className="max-h-[45%] shrink-0 pt-8" projects={items} expanded={new Set(expanded)} onToggle={toggle} onOpenProject={() => askToOpen(agentId)} onNewSession={start} />
}
