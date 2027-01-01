// The projects of the computer the desktop app runs on. The app answers `/projects` itself, whichever
// account is active.

import { api, ApiError, queryString } from '../api/client'
import { transport } from '../api/transport'
import type { ProjectBranch, ProjectFile, ProjectReview, ProjectRun, ProjectSession, ProjectSkill, ProjectSpec, ProjectState, ProjectSuggestion, ProjectApproval, Project, Scope, TreeEntry } from '../lib/projects'
import { topicKey } from './connection'
import { ChangedOnDisk, type ProjectEvent, type ProjectTransport } from './projects'
import { useTurns } from './turns'

const of = (projectId: string, rest = '') => `/projects/${encodeURIComponent(projectId)}${rest}`
const at = (scope: Scope, rest: string, query: Record<string, string> = {}) => of(scope.projectId, `/${rest}${queryString({ session: scope.topicId, ...query })}`)

const working = (agentId: string, topicId: string) => {
    const topic = useTurns.getState().topics[topicKey(agentId, topicId)]
    return !!topic && topic.phase !== 'idle'
}

/** What the person just said yes to. The call that asked is over, so the agent is told in a turn of its own. */
type Resume = { resume: { call_id: string; text: string } | null }
const tell = (scope: Scope, { resume }: Resume) => {
    if (resume) useTurns.getState().clientEvent(scope.agentId, scope.topicId, resume.text, undefined, resume.call_id)
}

/** Whether changing a conversation's branch would change files under an agent at work. */
async function folderInUse(scope: Scope, ownFolder: boolean): Promise<boolean> {
    if (working(scope.agentId, scope.topicId)) return true
    // It leaves the folder to the others.
    if (ownFolder) return false
    const sessions = await api.get<ProjectSession[]>(of(scope.projectId, '/sessions'))
    const mine = sessions.find((s) => s.topic_id === scope.topicId)
    return sessions.some((s) => s.worktree === mine?.worktree && s.branch === mine?.branch && working(scope.agentId, s.topic_id))
}

export function liveProjects(): ProjectTransport {
    return {
        list: (agentId) => api.get<Project[]>(`/projects${queryString({ agent: agentId })}`),
        open: (agentId, folder, name) => api.post<Project>('/projects', { agent_id: agentId, folder, name }),
        rename: (projectId, name) => api.patch<Project>(of(projectId), { name }),
        close: (projectId) => api.delete<void>(of(projectId)),
        pickFolder: async () => (await transport.desktop?.projects.pickFolder()) ?? null,
        sessions: (projectId) => api.get<ProjectSession[]>(of(projectId, '/sessions')),
        startSession: (projectId, topicId, branch) => api.post<void>(of(projectId, '/sessions'), { topic_id: topicId, branch }),
        endSession: (projectId, topicId) => api.delete<void>(of(projectId, `/sessions/${encodeURIComponent(topicId)}`)),
        state: (scope) => api.get<ProjectState>(at(scope, 'state')),
        tree: (scope, path) => api.get<TreeEntry[]>(at(scope, 'tree', { path })),
        file: (scope, path) => api.get<ProjectFile>(at(scope, 'file', { path })),
        save: async (scope, path, text, expected) => {
            try {
                return await api.put<ProjectFile>(at(scope, 'file', { path }), { text, expected_sha256: expected })
            } catch (e) {
                throw e instanceof ApiError && e.code === 'changed_on_disk' ? new ChangedOnDisk(e.message) : e
            }
        },
        diff: (scope, path) => api.get<string>(at(scope, 'diff', { path })),
        suggest: (scope, query) => api.get<ProjectSuggestion[]>(at(scope, 'suggest', { q: query })),
        branches: (scope) => api.get<ProjectBranch[]>(at(scope, 'branches')),
        branch: async (scope, name, how) => {
            if (await folderInUse(scope, how.worktree)) throw new Error('An agent is working in this folder. Wait until it is done, or stop it.')
            await api.post<void>(at(scope, 'branches'), { name, ...how })
        },
        acceptSettings: (scope, sha256) => api.post<void>(at(scope, 'settings/accept'), { sha256 }),
        approvals: (scope) => api.get<ProjectApproval[]>(at(scope, 'approvals')),
        answer: async (scope, approvalId, answer) => tell(scope, await api.post<Resume>(at(scope, `approvals/${encodeURIComponent(approvalId)}`), { answer })),
        choosePreset: (scope, preset) => api.post<void>(at(scope, 'settings/preset'), { preset }),
        reviews: (scope) => api.get<ProjectReview[]>(at(scope, 'reviews')),
        overrule: async (scope, reviewId) => tell(scope, await api.post<Resume>(at(scope, `reviews/${encodeURIComponent(reviewId)}/allow`))),
        runs: (scope) => api.get<ProjectRun[]>(at(scope, 'runs')),
        run: (scope, command) => api.post<ProjectRun>(at(scope, 'runs'), { command }),
        stop: (scope, runId) => api.post<void>(at(scope, `runs/${encodeURIComponent(runId)}/stop`)),
        specs: (scope) => api.get<string[]>(at(scope, 'specs')),
        spec: (scope, path) => api.get<ProjectSpec>(at(scope, 'spec', { path })),
        confirm: (scope, path, requirement) => api.post<void>(at(scope, 'spec/confirm'), { path, requirement }),
        agree: (scope, path) => api.post<void>(at(scope, 'spec/agree'), { path }),
        answerMockup: (scope, path, { target, sha256 }, note) => api.post<void>(at(scope, 'spec/mockup'), { path, target, sha256, note }),
        answerDecision: (scope, path, { id, sha256 }, note) => api.post<void>(at(scope, 'spec/decision'), { path, decision: id, sha256, note }),
        frame: async (scope, path) => {
            const { ticket } = await api.post<{ ticket: string }>(at(scope, 'frame'))
            const url = transport.desktop?.projects.frameUrl(ticket, path)
            if (!url) throw new Error('This window can’t show the page.')
            return url
        },
        address: async (scope, path) => (await api.get<{ url: string }>(at(scope, 'page-address', { path }))).url,
        openOutside: (scope, path) => api.post<void>(at(scope, 'open-outside'), { path }),
        reveal: (scope, path) => api.post<void>(at(scope, 'reveal'), { path }),
        skills: (projectId) => api.get<ProjectSkill[]>(of(projectId, '/skills')),
        look: (scope, open) => void api.post<void>(at(scope, 'watch'), { open }).catch(() => {}),
        subscribe: (listen) => {
            let stopped = false
            let stop = () => {}
            void transport.desktop?.projects.onChanged((event) => listen(event as ProjectEvent)).then((un) => (stopped ? un() : (stop = un)))
            return () => {
                stopped = true
                stop()
            }
        },
    }
}
