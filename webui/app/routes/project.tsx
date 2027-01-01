import { Button, EmptyState } from '@vizier/design'
import { useCallback, useEffect, useState } from 'react'
import { useLocation, useNavigate, useParams } from 'react-router'
import { newTopicId } from '../lib/newTopic'
import { PROJECT_SKILLS, projectChannel, projectHref } from '../lib/projects'
import { useProjects } from '../stores/projects'
import { OutsideAppChat } from '../screens/apps/OutsideAppChat'
import { ProjectWorkspace } from '../screens/projects/ProjectWorkspace'

/** A project of an agent's, on one of its conversations. */
export default function ProjectRoute() {
    const { agentId = '', projectId = '', topicId } = useParams()
    const navigate = useNavigate()
    const { state } = useLocation()
    const available = useProjects((s) => s.available)
    const project = useProjects((s) => s.projects[agentId]?.find((p) => p.id === projectId))
    const [looked, setLooked] = useState(false)

    useEffect(() => {
        let alive = true
        setLooked(false)
        void useProjects
            .getState()
            .load(agentId)
            .catch(() => {})
            .then(() => alive && setLooked(true))
        return () => {
            alive = false
        }
    }, [agentId, projectId])

    // Without a conversation in the address: the newest, else a new one.
    useEffect(() => {
        if (topicId || !project || !looked) return
        const newest = useProjects.getState().sessions[projectId]?.[0]?.topic_id
        navigate(projectHref(agentId, projectId, newest ?? newTopicId()), { replace: true })
    }, [agentId, projectId, topicId, project, looked, navigate])

    const open = useCallback((next: string) => navigate(projectHref(agentId, projectId, next)), [agentId, projectId, navigate])

    if (project) return topicId ? <ProjectWorkspace project={project} topicId={topicId} branch={(state as { branch?: string } | null)?.branch} onNavigate={open} /> : null
    // Closed, or on another computer. What was said is the agent's, and can be read and answered here.
    if (topicId && (!available || looked)) return <OutsideAppChat agentId={agentId} channel={projectChannel(projectId)} topicId={topicId} meta="webui · from a project" skills={PROJECT_SKILLS} />
    if (available && !looked) return null
    return (
        <div className="flex min-h-0 flex-1 items-center justify-center p-24">
            <EmptyState
                icon="folder"
                title={available ? 'This project isn’t open' : 'Projects open in the desktop app'}
                message={available ? 'It was closed, or it belongs to another agent. Its folder is untouched.' : 'Its folder is on the computer the desktop app runs on.'}
                action={available ? <Button onClick={() => useProjects.getState().askToOpen(agentId)}>Open a project</Button> : undefined}
            />
        </div>
    )
}
