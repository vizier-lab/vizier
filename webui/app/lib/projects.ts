// What a project's workspace knows and decides, apart from how it is drawn.

import type { DecisionState, MockupState, RequirementStatus } from '@vizier/design'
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
    /** Every one there is to choose, the project's own included. */
    presets: string[]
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
    /** What the agent says it is for. */
    intent?: string
    /** What "Always allow" would write; none where no rule would stop the question. */
    rule?: string
}

/** What a second model decided in the person's place, under the `auto` preset. */
export type ProjectReview = {
    id: string
    call_id: string
    kind: ProjectApproval['kind']
    /** The command, or the path. */
    target: string
    /** `overruled`: turned back, and the person allowed it once after all. */
    outcome: 'allowed' | 'refused' | 'overruled'
    reason: string
    /** The person's words it rested on. */
    asked_in?: string
    /** The command that ran on it. */
    run_id?: string
}

const PRESETS: Record<string, { label: string; about: string }> = {
    cautious: { label: 'Cautious', about: 'Asks before it changes a file or runs anything but the tests.' },
    balanced: { label: 'Balanced', about: 'Changes files freely, asks before each command.' },
    auto: { label: 'Auto', about: 'A second model checks each command against what you asked for, and asks you only when it can’t tell.' },
    free: { label: 'Free', about: 'Runs commands without a check. Still asks before it pushes or deletes.' },
}

/** The presets to choose from, in words. One of the project's own keeps its name, whatever it is. */
export const presetOptions = (names: string[]) => names.map((id) => ({ id, ...(PRESETS[id] ?? { label: id, about: 'Written in this project’s settings.' }) }))

/** The reviews of one stretch of work: every one turned back, and the newest of the others. */
export function shownReviews(reviews: ProjectReview[], calls: string[], limit = 4): { shown: ProjectReview[]; hidden: number } {
    const made = reviews.filter((r) => calls.includes(r.call_id))
    const quiet = made.filter((r) => r.outcome === 'allowed')
    const folded = new Set(quiet.slice(0, Math.max(0, quiet.length - limit)))
    return { shown: made.filter((r) => !folded.has(r)), hidden: folded.size }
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

export type Check = { text: string; command: boolean }

type Stands = {
    status: RequirementStatus
    /** What the status rests on. */
    why: string
    /** Words a person can confirm, and nobody has. */
    confirmable: boolean
}

/** One case a requirement holds in, proven on its own: "FR-001.2". */
export type Scenario = Stands & { id: string; text: string; check?: Check }

/** A requirement, or a success criterion ("SC-001"). */
export type Requirement = Stands & {
    id: string
    text: string
    /** The story it is part of. */
    story?: string
    /** Where it has no scenarios. */
    check?: Check
    scenarios: Scenario[]
    files: string[]
}

export type SpecStory = { id: string; title: string; priority?: string; text: string }

export type SpecMockup = {
    story?: string
    name: string
    /** As the spec writes it: a path from its folder, or an address. */
    target: string
    /** The file in the project; none for an address. */
    path?: string
    state: MockupState
    /** It was approved, and is another one now. */
    changed: boolean
    /** When it was answered, in ms. */
    at?: number
    /** Of what is shown: an answer names it, so it is for nothing newer. */
    sha256: string
}

/** Something the plan rests on: "AD1". The person approves it before the work is broken into tasks. */
export type SpecDecision = {
    id: string
    title: string
    /** The requirements it is there for. */
    serves: string[]
    options: { name: string; good: string; bad: string; chosen: boolean }[]
    why: string
    cost: string
    undo: string
    /** What would show that it is wrong. */
    wrong: string
    /** What else is written under it, as Markdown. */
    text: string
    state: Exclude<MockupState, 'missing'>
    /** It was approved, and says something else now. */
    changed: boolean
    /** When it was answered, in ms. */
    at?: number
    /** What the person asked to change. */
    note?: string
    sha256: string
    /** What its check says. `failed` is a run that did not pass, and not only files that changed. */
    proof: Stands & { check?: Check | null; failed: boolean }
}

/** Something to settle before agreeing, or that a document leaves out. `id` is what it is about. */
export type SpecOpen = { kind: 'question' | 'scenario' | 'mockup' | 'check' | 'decision' | 'design' | 'task' | 'unknown'; id: string; text: string }

export type SpecTask = { id: string; text: string; done: boolean; parallel: boolean; requirement?: string; group?: string }

export type SpecDocument = { kind: 'plan' | 'research' | 'contract' | 'tasks'; path: string; title: string; /** Its `##` headings. */ outline: string[] }

export type ProjectSpec = {
    /** Of the spec itself. */
    path: string
    title: string
    summary: string
    agreed: boolean
    stories: SpecStory[]
    mockups: SpecMockup[]
    decisions: SpecDecision[]
    requirements: Requirement[]
    questions: { id: string; text: string; requirement?: string }[]
    /** What stands between it and the person agreeing. */
    to_settle: SpecOpen[]
    /** What the plan and the tasks leave out. */
    gaps: SpecOpen[]
    /** The rest of the document, in order, as Markdown. */
    sections: { heading: string; body: string }[]
    tasks: SpecTask[]
    /** The documents beside it that exist. */
    documents: SpecDocument[]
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

/** "specs/012-dark-mode/spec.md" is 012, "Dark mode": the folder says what it is about, not the file. */
export function specName(path: string): { number?: string; words: string } {
    const name = /specs\/([^/]+?)(?:\.md|\/[^/]+\.md)$/.exec(path)?.[1] ?? path
    const [, number, rest] = /^(\d{1,4})-(.+)$/.exec(name) ?? [undefined, undefined, name]
    const words = rest.replaceAll('-', ' ')
    return { number, words: words.charAt(0).toUpperCase() + words.slice(1) }
}

/** The specs a search leaves: every word of it is in the name or begins the number. */
export function findSpecs(specs: string[], query: string): string[] {
    const asked = query.toLowerCase().split(/[\s-]+/).filter(Boolean)
    return specs.filter((path) => {
        const { number, words } = specName(path)
        const name = words.toLowerCase()
        return asked.every((word) => name.includes(word) || (!!number && (number.startsWith(word) || String(Number(number)) === word)))
    })
}

/** The spec a conversation works on until another is chosen: its branch's, otherwise the newest. */
export const specFor = (specs: string[], branch?: string | null): string | null =>
    specs.find((path) => {
        const folder = path.split('/')[1]
        const name = branch?.slice(branch.lastIndexOf('/') + 1)
        return !!name && (folder === name || folder.replace(/^\d{1,4}-/, '') === name)
    }) ??
    specs[0] ??
    null

/** The spec whose folder a file is in. */
export const specOf = (path: string): string | null => /^((?:.*\/)?specs\/[^/]+\/)/.exec(path)?.[1].concat('spec.md') ?? null

/** What a document beside a spec is; none for any other file. */
export function partOf(path: string): SpecDocument['kind'] | null {
    const [, name] = /(?:^|\/)specs\/[^/]+\/(plan|research|tasks|contracts\/[^/]+)\.md$/.exec(path) ?? []
    if (!name) return null
    return name.startsWith('contracts/') ? 'contract' : (name as SpecDocument['kind'])
}

const isMarkdown = (path: string) => /\.(md|markdown)$/i.test(path)
export const isHtml = (path: string) => /\.html?$/i.test(path)

/** How a file can be shown. The first is how it opens. */
export function modesOf(path: string): ReviewMode[] {
    if (isSpec(path) || partOf(path)) return ['structured', 'markdown', 'diff']
    return isMarkdown(path) || isHtml(path) ? ['preview', 'file', 'diff'] : ['file', 'diff']
}

export function modeLabel(path: string, mode: ReviewMode): string {
    if (mode === 'file') return isMarkdown(path) ? 'Markdown' : isHtml(path) ? 'HTML' : 'File'
    return { diff: 'Diff', structured: 'Structured', markdown: 'Markdown', preview: 'Rendered' }[mode]
}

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

/** An approved decision fails once its check does; one that waits for an answer is asked about first. */
export const decisionState = (d: SpecDecision): DecisionState => (d.state === 'approved' && d.proof.failed ? 'failed' : d.state)

/** The decisions that hold up the work. */
export const openDecisions = (spec: ProjectSpec) => spec.decisions.filter((d) => decisionState(d) !== 'approved')

const WORST: RequirementStatus[] = ['broken', 'waiting', 'building', 'draft', 'agreed', 'proven']

/** What a spec needs most, as one status. */
export const worstOf = (spec: ProjectSpec) => worstStatus(spec.requirements)

export const worstStatus = (of: { status: RequirementStatus }[]): RequirementStatus | undefined => WORST.find((s) => of.some((r) => r.status === s))

/** "D1 - Where is the theme kept?" as its id and its words. */
export const splitHeading = (heading: string): { id?: string; words: string } => {
    const [, id, words] = /^([A-Z]+\d+)\s*[-–—:·]\s*(.+)$/.exec(heading) ?? []
    return id ? { id, words } : { words: heading }
}

/** Whether a spec's section is where its open questions stand. */
export const isQuestions = (heading: string) => /^open question/i.test(heading)

/** The rows of the first table in some Markdown, without its head. */
export function tableRows(text: string): string[][] {
    const rows = text.split('\n').filter((line) => line.trim().startsWith('|'))
    return rows.slice(2).map((row) => row.trim().replace(/^\||\|$/g, '').split(/(?<!\\)\|/).map((cell) => cell.trim()))
}

/** A document's title, the words before its first heading, and its sections. */
export function sectionsOf(text: string): { title: string; lead: string; sections: { heading: string; body: string }[] } {
    let title = ''
    const lead: string[] = []
    const sections: { heading: string; body: string[] }[] = []
    let fenced = false
    for (const line of text.split('\n')) {
        if (line.trimStart().startsWith('```')) fenced = !fenced
        if (!fenced && !title && line.startsWith('# ')) title = line.slice(2).trim()
        else if (!fenced && line.startsWith('## ')) sections.push({ heading: line.slice(3).trim(), body: [] })
        else (sections.at(-1)?.body ?? lead).push(line)
    }
    return { title, lead: lead.join('\n').trim(), sections: sections.map((s) => ({ heading: s.heading, body: s.body.join('\n').trim() })) }
}

/** Whether what a reference points at is known to be gone. Only a path can be. */
export function isGone(r: Reference, changed: ChangedFile[]): boolean {
    return (r.kind === 'artifact' || r.kind === 'path') && changed.some((f) => f.kind === 'del' && f.path === r.path)
}

/** The skills every project has, whatever it brings along itself. */
export const PROJECT_SKILLS = [
    { name: 'specify', description: 'Write down what must be true before building it', source: 'built-in' },
    { name: 'clarify', description: 'Ask what a spec leaves open, before it is planned', source: 'built-in' },
    { name: 'plan', description: 'Plan how a spec will be built', source: 'built-in' },
    { name: 'tasks', description: 'Break a plan into tasks', source: 'built-in' },
    { name: 'implement', description: 'Build a spec, task by task', source: 'built-in' },
    { name: 'verify', description: 'Compare what was built with the spec', source: 'built-in' },
]
