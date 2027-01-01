import { create } from 'zustand'
import type { ApprovalAnswer } from '@vizier/design'
import { listTopics } from '../api/endpoints/chat'
import { isDesktop, transportReady } from '../api/transport'
import {
    closeFile,
    openFile,
    projectChannel,
    scopeKey,
    setMode,
    specOf,
    isSpec,
    type Project,
    type ProjectApproval,
    type ProjectBranch,
    type ProjectFile,
    type ProjectPage,
    type ProjectReview,
    type ProjectRun,
    type ProjectSession,
    type ProjectSkill,
    type ProjectSpec,
    type SpecDecision,
    type SpecMockup,
    type ProjectState,
    type ProjectSuggestion,
    type Review,
    type ReviewMode,
    type Scope,
    type TreeEntry,
} from '../lib/projects'
import { read, write } from '../lib/remember'

/** Something changed in a project: read again what is on screen. */
export type ProjectEvent =
    | { type: 'changed'; projectId: string; paths: string[] }
    | { type: 'run'; projectId: string; topicId: string; run: ProjectRun }
    | { type: 'approval'; projectId: string; topicId: string }
    | { type: 'review'; projectId: string; topicId: string }

/** Saving, when the file on disk is not the one that was read. */
export class ChangedOnDisk extends Error {}

/**
 * Where a project's folder is reached: the computer the desktop app runs on. The conversations are
 * not here: they are the agent's own, on the project's channel.
 */
export type ProjectTransport = {
    list: (agentId: string) => Promise<Project[]>
    open: (agentId: string, folder: string, name?: string) => Promise<Project>
    rename: (projectId: string, name: string) => Promise<Project>
    /** Forgets it. The folder stays as it is. */
    close: (projectId: string) => Promise<void>
    /** Asks the system for a folder; none where it was called off, or this window can't ask. */
    pickFolder?: () => Promise<string | null>
    sessions: (projectId: string) => Promise<ProjectSession[]>
    /** Does nothing for one that has started. Without a `branch` it works where the folder is. */
    startSession: (projectId: string, topicId: string, branch?: string) => Promise<void>
    endSession: (projectId: string, topicId: string) => Promise<void>
    /** Of the conversation's folder; with no `topicId`, of the project's own. */
    state: (scope: Scope) => Promise<ProjectState>
    tree: (scope: Scope, path: string) => Promise<TreeEntry[]>
    file: (scope: Scope, path: string) => Promise<ProjectFile>
    /** Throws `ChangedOnDisk` when `expected` is not what is there. */
    save: (scope: Scope, path: string, text: string, expected: string) => Promise<ProjectFile>
    /** Against the last commit, as a unified diff. */
    diff: (scope: Scope, path: string) => Promise<string>
    suggest: (scope: Scope, query: string) => Promise<ProjectSuggestion[]>
    branches: (scope: Scope) => Promise<ProjectBranch[]>
    /** `worktree`: in a folder of its own, for this conversation only. */
    branch: (scope: Scope, name: string, how: { create: boolean; worktree: boolean }) => Promise<void>
    acceptSettings: (scope: Scope, sha256: string) => Promise<void>
    /** Chooses what the agent may do here, in the person's own settings file. Choosing is accepting it. */
    choosePreset: (scope: Scope, preset: string) => Promise<void>
    /** What was decided in the person's place, oldest first. */
    reviews: (scope: Scope) => Promise<ProjectReview[]>
    /** Lets through once what the reviewer turned back, and tells the agent. */
    overrule: (scope: Scope, reviewId: string) => Promise<void>
    approvals: (scope: Scope) => Promise<ProjectApproval[]>
    answer: (scope: Scope, approvalId: string, answer: ApprovalAnswer) => Promise<void>
    runs: (scope: Scope) => Promise<ProjectRun[]>
    run: (scope: Scope, command: string) => Promise<ProjectRun>
    stop: (scope: Scope, runId: string) => Promise<void>
    specs: (scope: Scope) => Promise<string[]>
    spec: (scope: Scope, path: string) => Promise<ProjectSpec>
    confirm: (scope: Scope, path: string, requirement: string) => Promise<void>
    /** Refused while something is left to settle. */
    agree: (scope: Scope, path: string) => Promise<void>
    /** Approves a mockup as it was seen, or with a `note` says what to change in it. */
    answerMockup: (scope: Scope, path: string, mockup: Pick<SpecMockup, 'target' | 'sha256'>, note?: string) => Promise<void>
    /** The same for a decision of the plan. `path` is the spec's. */
    answerDecision: (scope: Scope, path: string, decision: Pick<SpecDecision, 'id' | 'sha256'>, note?: string) => Promise<void>
    /** The address an HTML file is shown at, apart from everything else in this window. */
    frame: (scope: Scope, path: string) => Promise<string>
    /** Where an HTML file is in the Browser tab, as a page that runs like any other. */
    address: (scope: Scope, path: string) => Promise<string>
    /** Opens an HTML file in the person's own browser. */
    openOutside: (scope: Scope, path: string) => Promise<void>
    /** Shows a file or folder in the system's file manager. */
    reveal: (scope: Scope, path: string) => Promise<void>
    skills: (projectId: string) => Promise<ProjectSkill[]>
    /** The text of a page, where there is no browser to show it in. */
    page?: (scope: Scope, url: string) => Promise<ProjectPage>
    /** Says that someone looks at the folder, with these files open: what other programs change there is told for a while. */
    look?: (scope: Scope, open: string[]) => void
    subscribe: (listen: (event: ProjectEvent) => void) => () => void
}

export type MainTab = 'chat' | 'review' | 'browser'
export type SideTab = 'spec' | 'files' | 'terminal'

/** How one conversation's workspace was left. Kept in this browser. */
export type WorkspaceView = {
    main: MainTab
    side: SideTab | null
    review: Review
    /** The spec it works on: the one opened last. */
    spec: string | null
    /** The newest reply when the person left the chat; replies after it are unread. */
    leftAt: string | null
    /** The Browser tab's address. */
    page: string
    changedOnly: boolean
    /** The folders open in the Files tab. */
    folders: string[]
}

/** What is known of one conversation's folder. */
export type Workspace = {
    state: ProjectState | null
    approvals: ProjectApproval[]
    reviews: ProjectReview[]
    runs: ProjectRun[]
    specs: string[]
    /** Goes up with every change in the folder: what is on screen is read again. */
    version: number
    /** Why the folder can't be read. */
    error: string | null
}

/** Text being edited and not saved, and the file it started from. */
export type FileEdit = { text: string; sha256: string }

/** A place to go to in a file: a quote's lines, a requirement, or a heading. `at` makes the same place twice two asks. */
export type PointAt = { path: string; lines?: [number, number]; requirement?: string; heading?: string; at: number }

type ProjectsStore = {
    /** Whether this window reaches a project host. Nothing about projects shows without one. */
    available: boolean
    projects: Record<string, Project[]>
    /** By project. */
    sessions: Record<string, ProjectSession[]>
    skills: Record<string, ProjectSkill[]>
    workspaces: Record<string, Workspace>
    views: Record<string, WorkspaceView>
    /** By conversation and path. */
    edits: Record<string, FileEdit>
    pointAt: Record<string, PointAt>
    /** A page to load in the Browser tab, by conversation, until the tab has taken it. */
    pageWanted: Record<string, string>
    expanded: string[]
    /** The agent a project is being opened for, while the dialog is up. */
    opening: string | null
    askToOpen: (agentId: string | null) => void
    load: (agentId: string) => Promise<void>
    refreshSessions: (projectId: string) => Promise<void>
    open: (agentId: string, folder: string, name?: string) => Promise<Project>
    close: (project: Project) => Promise<void>
    toggle: (projectId: string, open: boolean) => void
    /** Reads one conversation's folder and follows it; returns a stop function. */
    watch: (scope: Scope) => () => void
    refresh: (scope: Scope) => Promise<void>
    view: (scope: Scope, change: Partial<WorkspaceView> | ((view: WorkspaceView) => Partial<WorkspaceView>)) => void
    /** Shows a file in Review. */
    show: (scope: Scope, path: string, options?: { mode?: ReviewMode; lines?: [number, number]; requirement?: string; heading?: string }) => void
    /** Loads a page in the Browser tab. */
    openPage: (scope: Scope, url: string) => void
    pageTaken: (scope: Scope) => void
    closeFile: (scope: Scope, path: string) => void
    setMode: (scope: Scope, path: string, mode: ReviewMode) => void
    edit: (scope: Scope, path: string, edit: FileEdit | null) => void
}

const PREVIEW_KEY = 'vizier.projects.preview'
const EXPANDED_KEY = 'vizier.projects.expanded'
/** How often the host is told that someone still looks. It forgets after twice as long. */
const LOOK_MS = 15_000
const viewKey = (key: string) => `vizier.projects.view.${key}`

/** Sample projects in place of real ones, to try the screens without a desktop app. */
export const previewing = () => import.meta.env.DEV || read(PREVIEW_KEY, false)

let transport: Promise<ProjectTransport> | null = null

/** The project host. Loaded when a project is first asked for. */
export function projectHost(): Promise<ProjectTransport> {
    transport ??= isDesktop ? transportReady.then(() => import('./projectsLive')).then((m) => m.liveProjects()) : import('./projectsMock').then((m) => m.mockProjects())
    return transport
}

/** For tests. */
export const setProjectHost = (host: ProjectTransport | null) => {
    transport = host && Promise.resolve(host)
}

export const NEW_VIEW: WorkspaceView = { main: 'chat', side: null, review: { files: [], active: null }, spec: null, leftAt: null, page: '', changedOnly: false, folders: [] }
export const NO_WORKSPACE: Workspace = { state: null, approvals: [], reviews: [], runs: [], specs: [], version: 0, error: null }

const kept = new Map<string, WorkspaceView>()

/** How a conversation was left: what this page holds, else what the browser kept. One object per answer. */
export function viewOf(views: Record<string, WorkspaceView>, key: string): WorkspaceView {
    const held = views[key]
    if (held) return held
    if (!kept.has(key)) kept.set(key, { ...NEW_VIEW, ...read<Partial<WorkspaceView>>(viewKey(key), {}) })
    return kept.get(key)!
}

export const editKey = (scope: Scope, path: string) => `${scopeKey(scope)}:${path}`

const without = <T>(all: Record<string, T>, key: string) => {
    const { [key]: _gone, ...rest } = all
    return rest
}

const words = (e: unknown) => (e instanceof Error ? e.message : 'The folder could not be read.')

export const useProjects = create<ProjectsStore>()((set, get) => {
    const patch = (key: string, change: Partial<Workspace> | ((w: Workspace) => Partial<Workspace>)) =>
        set((s) => {
            const now = s.workspaces[key] ?? NO_WORKSPACE
            return { workspaces: { ...s.workspaces, [key]: { ...now, ...(typeof change === 'function' ? change(now) : change) } } }
        })

    return {
        available: isDesktop || previewing(),
        projects: {},
        sessions: {},
        skills: {},
        workspaces: {},
        views: {},
        edits: {},
        pointAt: {},
        pageWanted: {},
        expanded: read<string[]>(EXPANDED_KEY, []),
        opening: null,
        askToOpen: (opening) => set({ opening }),

        load: async (agentId) => {
            if (!get().available) return
            const list = await (await projectHost()).list(agentId)
            set((s) => ({ projects: { ...s.projects, [agentId]: list } }))
            await Promise.all(list.map((p) => get().refreshSessions(p.id)))
        },

        refreshSessions: async (projectId) => {
            const project = Object.values(get().projects).flat().find((p) => p.id === projectId)
            if (!project) return
            const host = await projectHost()
            // The host knows where each conversation works; what it is called is the agent's to say.
            const [held, topics] = await Promise.all([
                host.sessions(projectId),
                listTopics(project.agent_id, projectChannel(projectId)).catch(() => null),
            ])
            const sessions = held.map((h) => ({ ...h, title: topics?.find((t) => t.topic_id === h.topic_id)?.title ?? h.title }))
            set((s) => ({ sessions: { ...s.sessions, [projectId]: sessions } }))
        },

        open: async (agentId, folder, name) => {
            const project = await (await projectHost()).open(agentId, folder, name)
            await get().load(agentId)
            get().toggle(project.id, true)
            return project
        },

        close: async (project) => {
            await (await projectHost()).close(project.id)
            set((s) => ({ projects: { ...s.projects, [project.agent_id]: (s.projects[project.agent_id] ?? []).filter((p) => p.id !== project.id) } }))
        },

        toggle: (projectId, open) => {
            const expanded = [...get().expanded.filter((id) => id !== projectId), ...(open ? [projectId] : [])]
            write(EXPANDED_KEY, expanded)
            set({ expanded })
        },

        watch: (scope) => {
            const key = scopeKey(scope)
            let stopped = false
            let stop = () => {}
            void get().refresh(scope)
            void projectHost().then(async (host) => {
                if (stopped) return
                stop = host.subscribe((event) => {
                    if (event.projectId !== scope.projectId) return
                    if (event.type === 'changed') void get().refresh(scope)
                    // Another conversation's question changes how it stands in the sidebar.
                    if (event.type === 'approval') void get().refreshSessions(scope.projectId)
                    if (event.type === 'changed' || event.topicId !== scope.topicId) return
                    if (event.type === 'approval') void host.approvals(scope).then((approvals) => patch(key, { approvals }))
                    else if (event.type === 'review') void host.reviews(scope).then((reviews) => patch(key, { reviews }))
                    else patch(key, ({ runs }) => ({ runs: runs.some((r) => r.id === event.run.id) ? runs.map((r) => (r.id === event.run.id ? event.run : r)) : [...runs, event.run] }))
                })
                const look = () => {
                    const { review, spec } = viewOf(get().views, key)
                    host.look?.(scope, [...new Set([...review.files.map((f) => f.path), ...(spec ? [spec] : [])])])
                }
                look()
                const timer = setInterval(look, LOOK_MS)
                const unlisten = stop
                stop = () => {
                    unlisten()
                    clearInterval(timer)
                }
                const skills = await host.skills(scope.projectId).catch(() => [])
                set((s) => ({ skills: { ...s.skills, [scope.projectId]: skills } }))
            })
            return () => {
                stopped = true
                stop()
            }
        },

        refresh: async (scope) => {
            const key = scopeKey(scope)
            try {
                const host = await projectHost()
                const [state, approvals, reviews, runs, specs] = await Promise.all([host.state(scope), host.approvals(scope), host.reviews(scope), host.runs(scope), host.specs(scope)])
                patch(key, (w) => ({ state, approvals, reviews, runs, specs, version: w.version + 1, error: null }))
                await get().refreshSessions(scope.projectId)
            } catch (e) {
                patch(key, { error: words(e) })
            }
        },

        view: (scope, change) => {
            const key = scopeKey(scope)
            const now = viewOf(get().views, key)
            const next = { ...now, ...(typeof change === 'function' ? change(now) : change) }
            write(viewKey(key), next)
            set((s) => ({ views: { ...s.views, [key]: next } }))
        },

        show: (scope, path, { mode, lines, requirement, heading } = {}) => {
            const beside = specOf(path)
            const spec = isSpec(path) ? path : get().workspaces[scopeKey(scope)]?.specs.includes(beside ?? '') ? beside : null
            // The lines of a quote are the file's own, so they are shown in the file.
            get().view(scope, (v) => ({ main: 'review', review: openFile(v.review, path, mode ?? (lines ? 'file' : requirement || heading ? 'structured' : undefined)), ...(spec ? { spec } : {}) }))
            const key = scopeKey(scope)
            set((s) => ({ pointAt: lines || requirement || heading ? { ...s.pointAt, [key]: { path, lines, requirement, heading, at: Date.now() } } : without(s.pointAt, key) }))
        },

        openPage: (scope, url) => {
            get().view(scope, { main: 'browser', page: url })
            set((s) => ({ pageWanted: { ...s.pageWanted, [scopeKey(scope)]: url } }))
        },

        pageTaken: (scope) => set((s) => ({ pageWanted: without(s.pageWanted, scopeKey(scope)) })),

        closeFile: (scope, path) => {
            get().view(scope, (v) => ({ review: closeFile(v.review, path) }))
            get().edit(scope, path, null)
        },

        setMode: (scope, path, mode) => get().view(scope, (v) => ({ review: setMode(v.review, path, mode) })),

        edit: (scope, path, edit) => {
            const key = editKey(scope, path)
            set((s) => ({ edits: edit ? { ...s.edits, [key]: edit } : without(s.edits, key) }))
        },
    }
})

/** The projects open with an agent, for a component. */
const NO_PROJECTS: Project[] = []
export const useAgentProjects = (agentId: string | undefined) => useProjects((s) => (agentId && s.projects[agentId]) || NO_PROJECTS)
