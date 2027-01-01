import { MenuItem, MoreMenu, ProjectTree, type ProjectTreeItem } from '@vizier/design'
import { useEffect, useMemo, useState } from 'react'
import { useLocation, useNavigate } from 'react-router'
import { newTopicId } from '../../lib/newTopic'
import { unreadAt } from '../../lib/notifications'
import { projectChannel, projectHref } from '../../lib/projects'
import { topicKey } from '../../stores/connection'
import { useNotifications } from '../../stores/notifications'
import { projectHost, useAgentProjects, useProjects } from '../../stores/projects'
import { toast } from '../../stores/toasts'
import { useTurns } from '../../stores/turns'
import { DeleteConversation, type DeleteTarget } from '../chat/DeleteConversation'

/** The agent's open projects, above its sessions. Nothing at all until one is opened. */
export function ProjectSidebar({ agentId }: { agentId: string }) {
    const navigate = useNavigate()
    const { pathname } = useLocation()
    const projects = useAgentProjects(agentId)
    const sessions = useProjects((s) => s.sessions)
    const expanded = useProjects((s) => s.expanded)
    const { load, toggle, close, askToOpen } = useProjects.getState()
    const [deleting, setDeleting] = useState<(DeleteTarget & { projectId: string }) | null>(null)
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

    const items = useMemo(
        () =>
            projects.map((p): ProjectTreeItem => {
                const list = sessions[p.id] ?? []
                const names = [...new Set([...list.map((s) => s.branch ?? ''), p.branch ?? ''])]
                return {
                    id: p.id,
                    name: p.name,
                    folder: p.folder,
                    branch: p.branch ?? undefined,
                    branches: names.map((name) => ({
                        name,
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
        [projects, sessions, turns, chats, here?.id, topicHere, agentId] // eslint-disable-line react-hooks/exhaustive-deps
    )
    if (!projects.length) return null

    const start = (projectId: string, branch: string) => {
        // One that nothing was said in yet is as good as new.
        const unused = sessions[projectId]?.find((s) => (s.branch ?? '') === branch && !s.title)
        navigate(projectHref(agentId, projectId, unused?.topic_id ?? newTopicId()), { state: { branch: branch || undefined } })
    }
    const askToDelete = (projectId: string, topic: string) => {
        const title = items.find((p) => p.id === projectId)?.branches.flatMap((b) => b.sessions).find((s) => s.key === topic)?.title
        setDeleting({ projectId, topic, title: title ?? 'New conversation' })
    }
    const deleted = async (projectId: string, topic: string) => {
        if (here?.id === projectId && topicHere === topic) navigate(projectHref(agentId, projectId, newTopicId()))
        try {
            await (await projectHost()).endSession(projectId, topic)
            await useProjects.getState().refreshSessions(projectId)
        } catch (e) {
            toast.error("Couldn't update the project's conversations", e instanceof Error ? e.message : undefined)
        }
    }
    return (
        <>
            <ProjectTree
                className="max-h-[45%] shrink-0 pt-8"
                projects={items}
                expanded={new Set(expanded)}
                onToggle={toggle}
                onOpenProject={() => askToOpen(agentId)}
                onNewSession={start}
                onDeleteSession={askToDelete}
            />
            <DeleteConversation
                agentId={agentId}
                channel={deleting ? projectChannel(deleting.projectId) : undefined}
                target={deleting}
                onClose={() => setDeleting(null)}
                onDeleted={(topic) => deleting && void deleted(deleting.projectId, topic)}
            />
        </>
    )
}
