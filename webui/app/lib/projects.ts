// What a project's workspace knows and decides, apart from how it is drawn.

import type { RequirementStatus } from '@vizier/design'
import { sideChannel } from '../api/endpoints/chat'
import type { ChatMessage } from '../api/frames'
import type { Reference } from './references'

/** A folder an agent works in. */
export type Project = {
    id: string
    agent_id: string
    name: string
    folder: string
    /** The branch checked out in the folder itself; none where it is not a git repository. */
    branch: string | null
}

export type ProjectSession = {
    topic_id: string
    title: string
    branch: string | null
    /** It works in a folder of its own. */
    worktree: boolean
    /** Where its spec stands, at worst. */
    status?: RequirementStatus
    proven?: { done: number; total: number }
}

export type ChangedFile = { path: string; kind: 'add' | 'mod' | 'del'; added: number; removed: number }

/** What a settings file asks for beyond what the person accepted, or why it can't be used. */
export type SettingsChange = { file: string; sha256: string; widens: string[]; problem?: string }

export type ProjectState = {
    branch: string | null
    worktree: boolean
    changed: ChangedFile[]
    /** The preset in force. */
    preset: string
    settings: SettingsChange | null
    /** The instruction files the agent works under. */
    instructions: string[]
}

export type TreeEntry = { path: string; name: string; kind: 'folder' | 'file' }

export type ProjectFile = {
    path: string
    /** None for a file that is described and not shown: `note` says why. */
    text: string | null
    note?: string
    sha256: string
    /** Changed lines against the last commit, by number from 1. */
    marks: Record<number, 'add' | 'mod' | 'del'>
}

export type ProjectBranch = { name: string; current: boolean; worktree: boolean }

export type ProjectApproval = {
    id: string
    kind: 'read' | 'edit' | 'test' | 'shell' | 'commit' | 'external' | 'destructive' | 'outside' | 'secret' | 'settings'
    /** The command, or the path. */
    target: string
    /** Which rule asked, in words. */
    reason: string
    /** What "Always allow" would write; none for what always asks. */
    rule?: string
}

export type ProjectRun = {
    id: string
    by: 'agent' | 'person'
    command: string
    state: 'running' | 'done' | 'interrupted'
    exit_code: number | null
    output: string
    truncated: boolean
    duration_ms: number | null
}

export type Requirement = {
    id: string
    text: string
    status: RequirementStatus
    check?: { text: string; command: boolean }
    /** What the status rests on. */
    why: string
    files: string[]
    /** Words a person can confirm, and nobody has. */
    confirmable: boolean
}

export type SpecTask = { id: string; text: string; done: boolean; requirement?: string }

export type ProjectSpec = {
    /** Of the spec itself. */
    path: string
    title: string
    summary: string
    agreed: boolean
    requirements: Requirement[]
    /** The rest of the document, in order, as Markdown. */
    sections: { heading: string; body: string }[]
    tasks: SpecTask[]
    /** The files beside it that exist: the plan, the tasks. */
    beside: string[]
}

export type ProjectSkill = { name: string; description: string }

export type ProjectSuggestion = { kind: 'path' | 'folder'; path: string }

export type ProjectPage = { url: string; title: string; text: string }

/** One conversation of a project: files, git and commands are those of the folder it works in. */
export type Scope = { agentId: string; projectId: string; topicId: string }

export const scopeKey = (s: Scope) => `${s.projectId}/${s.topicId}`

// ---- Addresses ----

const PREFIX = sideChannel('project-')

/** The wire channel a project's conversations are held on. */
export const projectChannel = (projectId: string) => `${PREFIX}${projectId}`

export const projectIdOf = (channel: string | null | undefined): string | null =>
    channel?.startsWith(PREFIX) && channel.length > PREFIX.length ? channel.slice(PREFIX.length) : null

export const projectHref = (agentId: string, projectId: string, topicId?: string) =>
    `/${agentId}/projects/${encodeURIComponent(projectId)}${topicId ? `/${encodeURIComponent(topicId)}` : ''}`

// ---- Open files ----

export type ReviewMode = 'file' | 'diff' | 'structured' | 'markdown' | 'preview'

export type OpenFile = { path: string; mode: ReviewMode }

export type Review = { files: OpenFile[]; active: string | null }

export const isSpec = (path: string) => /(^|\/)specs\/([^/]+\/spec|[^/]+)\.md$/.test(path)

/** How a file can be shown. The first is how it opens. */
export function modesOf(path: string): ReviewMode[] {
    if (isSpec(path)) return ['structured', 'markdown']
    return /\.(md|markdown)$/i.test(path) ? ['preview', 'file', 'diff'] : ['file', 'diff']
}

export const MODE_LABEL: Record<ReviewMode, string> = { file: 'File', diff: 'Diff', structured: 'Structured', markdown: 'Markdown', preview: 'Preview' }

/** Opens a file, or goes to it where it is open already. Without a `mode` it keeps the one it had. */
export function openFile(review: Review, path: string, mode?: ReviewMode): Review {
    const allowed = modesOf(path)
    const wanted = mode && allowed.includes(mode) ? mode : undefined
    const held = review.files.some((f) => f.path === path)
    return {
        active: path,
        files: held
            ? review.files.map((f) => (f.path === path && wanted ? { ...f, mode: wanted } : f))
            : [...review.files, { path, mode: wanted ?? allowed[0] }],
    }
}

/** Closes one file. The one that takes its place in the row is next; at the end of the row, the one before it. */
export function closeFile(review: Review, path: string): Review {
    const at = review.files.findIndex((f) => f.path === path)
    if (at < 0) return review
    const files = review.files.filter((f) => f.path !== path)
    if (review.active !== path) return { ...review, files }
    return { files, active: (files[at] ?? files[at - 1])?.path ?? null }
}

export const setMode = (review: Review, path: string, mode: ReviewMode): Review =>
    modesOf(path).includes(mode) ? { ...review, files: review.files.map((f) => (f.path === path ? { ...f, mode } : f)) } : review

// ---- What the agent is doing ----

const replyTime = (e: ChatMessage) => (e.content.Response && e.timestamp ? Date.parse(e.timestamp) : NaN)

/** When the newest reply was made, by the server's clock: what was there when the person left the chat. */
export function lastReplyAt(entries: ChatMessage[]): string | null {
    let last: ChatMessage | null = null
    for (const e of entries) if (replyTime(e) > (last ? replyTime(last) : -Infinity)) last = e
    return last?.timestamp ?? null
}

/** Replies newer than the one that was last when the person left the chat. */
export const unreadSince = (entries: ChatMessage[], leftAt: string | null): number =>
    entries.filter((e) => replyTime(e) > (leftAt ? Date.parse(leftAt) : -Infinity)).length

export type Activity = { state: 'working' | 'finished' | 'answered'; words: string; /** What a dismissal hides. */ key: string }

/** The one thing to say above the message box while the chat is out of sight. What needs the person comes first. */
export function activityOf(now: {
    /** The turn that runs, and its step. */
    working: { id: string; step: string } | null
    /** The newest reply nobody has seen. */
    finished: { id: string; words: string } | null
    /** What the person answered last. */
    answered?: { id: string; words: string } | null
}): Activity | null {
    if (now.working) return { state: 'working', words: now.working.step, key: `working:${now.working.id}` }
    if (now.finished) return { state: 'finished', words: now.finished.words, key: `finished:${now.finished.id}` }
    if (now.answered) return { state: 'answered', words: now.answered.words, key: `answered:${now.answered.id}` }
    return null
}

/** A dismissal is for one state: the next one shows again. */
export const shownActivity = (activity: Activity | null, dismissed: string | null) => (activity && activity.key !== dismissed ? activity : null)

export function approvalTitle(a: ProjectApproval): string {
    switch (a.kind) {
        case 'read':
            return 'Read a file?'
        case 'edit':
            return 'Change a file?'
        case 'commit':
            return 'Commit the changes?'
        case 'destructive':
            return 'Run a command that deletes?'
        case 'outside':
            return 'Work outside the project?'
        case 'secret':
            return 'Open a file that may hold secrets?'
        case 'settings':
            return 'Change what is allowed?'
        case 'external':
            return 'Send something outside?'
        default:
            return 'Run a command?'
    }
}

// ---- Mentions ----

/** An `@` token at the end of the text. An address such as `me@here` is not one. */
export function mentionToken(value: string): { start: number; query: string } | null {
    const match = /(^|\s)@([^\s@]*)$/.exec(value)
    return match && { start: match.index + match[1].length, query: match[2] }
}

/** The token goes: what it named stands above the text instead. */
export const withoutMention = (value: string) => {
    const token = mentionToken(value)
    return token ? value.slice(0, token.start) : value
}

// ---- Figures ----

export const changedTotals = (changed: ChangedFile[]) => changed.reduce((t, f) => ({ added: t.added + f.added, removed: t.removed + f.removed }), { added: 0, removed: 0 })

export const provenOf = (spec: ProjectSpec) => ({ done: spec.requirements.filter((r) => r.status === 'proven').length, total: spec.requirements.length })

const WORST: RequirementStatus[] = ['broken', 'waiting', 'building', 'draft', 'agreed', 'proven']

/** What a spec needs most, as one status. */
export const worstOf = (spec: ProjectSpec): RequirementStatus | undefined => WORST.find((s) => spec.requirements.some((r) => r.status === s))

/** Whether what a reference points at is known to be gone. Only a path can be. */
export function isGone(r: Reference, changed: ChangedFile[]): boolean {
    return (r.kind === 'artifact' || r.kind === 'path') && changed.some((f) => f.kind === 'del' && f.path === r.path)
}
