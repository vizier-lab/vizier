// Sample projects, held in this browser: the screens can be tried without a desktop app behind them.
// Files, git, commands and settings are made up. The conversations are the agent's own and real.

import type { RequirementStatus } from '@vizier/design'
import { nanoid } from 'nanoid'
import {
    isSpec,
    provenOf,
    scopeKey,
    worstOf,
    type ChangedFile,
    type Project,
    type ProjectApproval,
    type ProjectRun,
    type ProjectSession,
    type ProjectSpec,
    type Requirement,
    type Scope,
    type SettingsChange,
} from '../lib/projects'
import { read, write } from '../lib/remember'
import { ChangedOnDisk, type ProjectEvent, type ProjectTransport } from './projects'
import { BRANCHES, COMMITTED, PAGE, WORKING } from './projectsSample'

type Session = { topic: string; branch: string; worktree: boolean; title: string }
type Kept = { projects: Project[]; sessions: Record<string, Session[]> }

const KEY = 'vizier.projects.sample'

/** One checkout: what is on disk, against what is committed. */
type Folder = { base: Record<string, string>; now: Record<string, string> }

type DiffRow = { kind: 'ctx' | 'add' | 'del'; text: string }

const linesOf = (text: string) => (text === '' ? [] : text.replace(/\n$/, '').split('\n'))

/** The longest common lines kept, the rest removed or added. The samples are short, so a plain table does. */
export function diffRows(before: string, after: string): DiffRow[] {
    const a = linesOf(before)
    const b = linesOf(after)
    const same: number[][] = Array.from({ length: a.length + 1 }, () => new Array<number>(b.length + 1).fill(0))
    for (let i = a.length - 1; i >= 0; i--) for (let j = b.length - 1; j >= 0; j--) same[i][j] = a[i] === b[j] ? same[i + 1][j + 1] + 1 : Math.max(same[i + 1][j], same[i][j + 1])
    const rows: DiffRow[] = []
    let i = 0
    let j = 0
    while (i < a.length || j < b.length) {
        if (i < a.length && j < b.length && a[i] === b[j]) {
            rows.push({ kind: 'ctx', text: a[i] })
            i++
            j++
        } else if (i < a.length && (j >= b.length || same[i + 1][j] >= same[i][j + 1])) rows.push({ kind: 'del', text: a[i++] })
        else rows.push({ kind: 'add', text: b[j++] })
    }
    return rows
}

/** The changed lines of the file as it is now. Lines that replace others are changed, not added. */
export function marksOf(rows: DiffRow[]): Record<number, 'add' | 'mod' | 'del'> {
    const marks: Record<number, 'add' | 'mod' | 'del'> = {}
    let no = 1
    let removed = 0
    for (const r of rows) {
        if (r.kind === 'del') {
            removed++
            continue
        }
        if (r.kind === 'add') {
            marks[no] = removed > 0 ? 'mod' : 'add'
            removed = Math.max(0, removed - 1)
        } else {
            if (removed > 0) marks[no] = 'del'
            removed = 0
        }
        no++
    }
    return marks
}

const AROUND = 3

function unified(rows: DiffRow[]): string {
    const near = rows.map((_, i) => rows.slice(Math.max(0, i - AROUND), i + AROUND + 1).some((r) => r.kind !== 'ctx'))
    const out: string[] = []
    let a = 1
    let b = 1
    rows.forEach((r, i) => {
        if (near[i]) {
            if (!near[i - 1]) {
                const end = near.indexOf(false, i)
                const hunk = rows.slice(i, end < 0 ? undefined : end)
                out.push(`@@ -${a},${hunk.filter((h) => h.kind !== 'add').length} +${b},${hunk.filter((h) => h.kind !== 'del').length} @@`)
            }
            out.push(`${{ ctx: ' ', add: '+', del: '-' }[r.kind]}${r.text}`)
        }
        if (r.kind !== 'add') a++
        if (r.kind !== 'del') b++
    })
    return out.join('\n')
}

/** Tells one text from another; nothing here needs a real digest. */
const digest = (text: string) => {
    let h = 5381
    for (let i = 0; i < text.length; i++) h = (Math.imul(h, 33) ^ text.charCodeAt(i)) >>> 0
    return `${h.toString(16)}-${text.length}`
}

const REQUIREMENT = /^- \*\*(R\d+|FR-\d+)\*\*:\s*(.+)$/

type Standing = Pick<Requirement, 'status' | 'why' | 'confirmable'>

/** Where the sample spec's requirements stand, before anyone does anything. */
const STANDING: Record<string, Standing> = {
    R1: { status: 'proven', why: '`cargo test -p vizier-core evicts_stalled_subscriber` ended with exit 0 at 11:52, on commit 4be1c07. Its files are unchanged since.', confirmable: false },
    R2: { status: 'proven', why: 'You confirmed it in this conversation at 11:58.', confirmable: false },
    R3: { status: 'waiting', why: 'This check is in words, and nobody has confirmed it yet.', confirmable: true },
    R4: { status: 'agreed', why: 'Its check has not run yet.', confirmable: false },
}

export function readSpec(path: string, text: string, tasks: string | undefined, beside: string[], standing: Record<string, Standing>): ProjectSpec {
    const requirements: Requirement[] = []
    const sections: { heading: string; body: string }[] = []
    const summary: string[] = []
    let title = path
    let agreed = false
    let open: { heading: string; body: string[] } | null = null
    const shut = () => {
        const body = open?.body.join('\n').trim()
        if (open && body) sections.push({ heading: open.heading, body })
    }
    for (const line of text.split('\n')) {
        const found = REQUIREMENT.exec(line)
        const last = requirements.at(-1)
        const check = /^\s+- Check:\s*(.+)$/.exec(line)?.[1]
        const files = /^\s+- Files:\s*(.+)$/.exec(line)?.[1]
        if (line.startsWith('# ')) title = line.slice(2).trim()
        else if (/^Status:/i.test(line)) agreed = /agreed/i.test(line)
        else if (line.startsWith('## ')) {
            shut()
            open = { heading: line.slice(3).trim(), body: [] }
        } else if (found) {
            const stands = standing[found[1]] ?? { status: (agreed ? 'agreed' : 'draft') as RequirementStatus, why: 'Its check has not run yet.', confirmable: false }
            requirements.push({ id: found[1], text: found[2], files: [], ...stands })
        } else if (check && last) {
            const command = /^`([^`]+)`$/.exec(check)
            last.check = { text: command?.[1] ?? check, command: !!command }
        } else if (files && last) last.files = [...files.matchAll(/`([^`]+)`/g)].map((m) => m[1])
        else if (open) open.body.push(line)
        else if (line.trim()) summary.push(line.trim())
    }
    shut()
    return {
        path,
        title,
        summary: summary.join(' '),
        agreed,
        requirements,
        sections,
        beside,
        tasks: [...(tasks ?? '').matchAll(/^- \[( |x|X)\] (\S+) (?:\[(R\d+|FR-\d+)\] )?(.+)$/gm)].map((m) => ({ id: m[2], done: m[1] !== ' ', requirement: m[3], text: m[4] })),
    }
}

const wait = (ms: number) => new Promise((done) => setTimeout(done, ms))

/** What a few commands print here; anything else is not found. */
function output(command: string, folder: Folder, branch: string, changed: ChangedFile[]): { lines: string[]; code: number } {
    if (/^git status/.test(command)) return { lines: [`On branch ${branch}`, ...changed.map((f) => `        ${{ add: 'new file', mod: 'modified', del: 'deleted' }[f.kind]}:   ${f.path}`)], code: 0 }
    if (/^ls\b/.test(command)) return { lines: [...new Set(Object.keys(folder.now).map((p) => p.split('/')[0]))].sort(), code: 0 }
    if (/^echo\b/.test(command)) return { lines: [command.slice(5)], code: 0 }
    if (/^cargo test/.test(command))
        return {
            lines: ['   Compiling vizier-core v0.14.0', '    Finished `test` profile in 1.12s', '     Running unittests src/lib.rs', '', 'running 3 tests', 'test agents::stream::evicts_stalled_subscriber ... ok', 'test agents::stream::keeps_the_order ... ok', 'test webhooks::backoff_doubles ... FAILED', '', 'test result: FAILED. 2 passed; 1 failed'],
            code: 101,
        }
    return { lines: [`zsh: command not found: ${command.split(' ')[0]}`], code: 127 }
}

export function mockProjects(): ProjectTransport {
    const kept = read<Kept>(KEY, { projects: [], sessions: {} })
    const keep = () => write(KEY, kept)
    const folders = new Map<string, Folder>()
    const approvals = new Map<string, ProjectApproval[]>()
    const runs = new Map<string, ProjectRun[]>()
    const standing = new Map<string, Record<string, Standing>>()
    const accepted = new Set<string>()
    const listeners = new Set<(event: ProjectEvent) => void>()
    const tell = (event: ProjectEvent) => listeners.forEach((l) => l(event))

    const project = (id: string) => {
        const found = kept.projects.find((p) => p.id === id)
        if (!found) throw new Error('This project is not open any more.')
        return found
    }
    const session = (scope: Scope) => kept.sessions[scope.projectId]?.find((s) => s.topic === scope.topicId)
    const branchOf = (scope: Scope) => session(scope)?.branch ?? project(scope.projectId).branch ?? 'master'

    /** The checkout of a branch. Work is only under way on the sample's own branch. */
    const folderOf = (projectId: string, branch: string): Folder => {
        const key = `${projectId}#${branch}`
        if (!folders.has(key)) folders.set(key, { base: { ...COMMITTED }, now: { ...COMMITTED, ...(branch === BRANCHES[1] ? WORKING : {}) } })
        return folders.get(key)!
    }
    const at = (scope: Scope) => folderOf(scope.projectId, branchOf(scope))

    const changedIn = ({ base, now }: Folder): ChangedFile[] =>
        [...new Set([...Object.keys(base), ...Object.keys(now)])].sort().flatMap((path): ChangedFile[] => {
            if (base[path] === now[path]) return []
            const rows = diffRows(base[path] ?? '', now[path] ?? '')
            const count = (kind: DiffRow['kind']) => rows.filter((r) => r.kind === kind).length
            return [{ path, kind: !(path in base) ? 'add' : !(path in now) ? 'del' : 'mod', added: count('add'), removed: count('del') }]
        })

    const settingsOf = (projectId: string, folder: Folder): { preset: string; change: SettingsChange | null } => {
        const file = '.vizier/settings.json'
        const text = folder.now[file]
        if (text === undefined) return { preset: 'cautious', change: { file, sha256: '', widens: [], problem: 'There is no settings file, so every change is asked about.' } }
        const sha256 = digest(text)
        try {
            const { permissions = {} } = JSON.parse(text) as { permissions?: { preset?: string; allow?: string[] } }
            const { permissions: was = {} } = JSON.parse(folder.base[file] ?? '{}') as { permissions?: { allow?: string[] } }
            const widens = (permissions.allow ?? []).filter((rule) => !was.allow?.includes(rule)).map((rule) => `Allows ${rule} without asking`)
            return { preset: permissions.preset ?? 'cautious', change: widens.length && !accepted.has(`${projectId}:${sha256}`) ? { file, sha256, widens } : null }
        } catch {
            return { preset: 'cautious', change: { file, sha256: '', widens: [], problem: 'The file is not valid JSON, so every change is asked about.' } }
        }
    }

    const specsIn = (folder: Folder) => Object.keys(folder.now).filter(isSpec).sort()
    const specAt = (folder: Folder, key: string, path: string) => {
        const text = folder.now[path]
        if (text === undefined) throw new Error('This spec is not there any more.')
        const dir = path.slice(0, path.lastIndexOf('/') + 1)
        const beside = ['plan.md', 'tasks.md'].map((name) => dir + name).filter((p) => p in folder.now)
        return readSpec(path, text, folder.now[`${dir}tasks.md`], beside, standing.get(key) ?? STANDING)
    }

    const fileAt = (scope: Scope, path: string) => {
        const { base, now } = at(scope)
        const text = now[path]
        if (text === undefined) return { path, text: null, note: 'This file is not there any more.', sha256: '', marks: {} }
        return { path, text, sha256: digest(text), marks: path in base ? marksOf(diffRows(base[path], text)) : {} }
    }

    const changed = (projectId: string, paths: string[] = []) => tell({ type: 'changed', projectId, paths })

    return {
        list: async (agentId) => kept.projects.filter((p) => p.agent_id === agentId),
        open: async (agentId, folder, name) => {
            const path = folder.trim().replace(/(.)[/\\]+$/, '$1')
            if (!/^(~|\/|[A-Za-z]:\\)/.test(path)) throw new Error('Give the whole path of the folder, such as ~/projects/vizier.')
            const known = kept.projects.find((p) => p.agent_id === agentId && p.folder === path)
            if (known) return known
            const made: Project = { id: `p${nanoid(8).replace(/[^A-Za-z0-9]/g, '0')}`, agent_id: agentId, name: name?.trim() || path.split(/[/\\]/).at(-1) || path, folder: path, branch: BRANCHES[0] }
            kept.projects.push(made)
            keep()
            return made
        },
        rename: async (id, name) => {
            const found = project(id)
            found.name = name
            keep()
            return { ...found }
        },
        close: async (id) => {
            kept.projects = kept.projects.filter((p) => p.id !== id)
            delete kept.sessions[id]
            keep()
        },
        sessions: async (id) =>
            (kept.sessions[id] ?? []).map((s): ProjectSession => {
                const folder = folderOf(id, s.branch)
                const [path] = specsIn(folder)
                const spec = s.branch === BRANCHES[1] && path ? specAt(folder, `${id}/${s.topic}`, path) : null
                // Something asked and not answered needs the person whatever the spec says.
                const asked = !!approvals.get(`${id}/${s.topic}`)?.length
                return { topic_id: s.topic, title: s.title, branch: s.branch, worktree: s.worktree, ...(spec ? { status: worstOf(spec), proven: provenOf(spec) } : {}), ...(asked ? { status: 'waiting' } : {}) }
            }),
        startSession: async (id, topic, branch) => {
            const all = (kept.sessions[id] ??= [])
            if (all.some((s) => s.topic === topic)) return
            const on = branch ?? BRANCHES[1]
            all.unshift({ topic, branch: on, worktree: on !== project(id).branch, title: '' })
            keep()
            // Each new conversation starts with a request waiting, so there is one to answer.
            approvals.set(`${id}/${topic}`, [{ id: nanoid(6), kind: 'commit', target: 'git commit -m "fix(stream): evict lagged subscribers"', reason: 'Commits ask under balanced.', rule: 'commit' }])
        },
        endSession: async (id, topic) => {
            kept.sessions[id] = (kept.sessions[id] ?? []).filter((s) => s.topic !== topic)
            keep()
        },
        state: async (scope) => {
            const folder = at(scope)
            const { preset, change } = settingsOf(scope.projectId, folder)
            return { branch: branchOf(scope), worktree: !!session(scope)?.worktree, changed: changedIn(folder), preset, settings: change, instructions: ['AGENTS.md', 'CLAUDE.md'].filter((p) => p in folder.now) }
        },
        tree: async (scope, path) => {
            const { now } = at(scope)
            const prefix = path ? `${path}/` : ''
            const names = [...new Set(Object.keys(now).filter((p) => p.startsWith(prefix)).map((p) => p.slice(prefix.length).split('/')[0]))]
            return names
                .map((name) => ({ name, path: prefix + name, kind: prefix + name in now ? ('file' as const) : ('folder' as const) }))
                .sort((a, b) => a.kind.localeCompare(b.kind) * -1 || a.name.localeCompare(b.name))
        },
        file: async (scope, path) => fileAt(scope, path),
        save: async (scope, path, text, expected) => {
            const folder = at(scope)
            if (path in folder.now && digest(folder.now[path]) !== expected) throw new ChangedOnDisk('The file changed since you opened it.')
            folder.now[path] = text
            // Saving the settings by hand is accepting them.
            if (path === '.vizier/settings.json') accepted.add(`${scope.projectId}:${digest(text)}`)
            changed(scope.projectId, [path])
            return fileAt(scope, path)
        },
        diff: async (scope, path) => {
            const { base, now } = at(scope)
            return base[path] === now[path] ? '' : unified(diffRows(base[path] ?? '', now[path] ?? ''))
        },
        suggest: async (scope, query) => {
            const files = Object.keys(at(scope).now)
            const dirs = [...new Set(files.flatMap((p) => p.split('/').slice(0, -1).map((_, i, all) => all.slice(0, i + 1).join('/'))))]
            const q = query.toLowerCase()
            const name = (p: string) => p.slice(p.lastIndexOf('/') + 1).toLowerCase()
            return [...files.map((path) => ({ kind: 'path' as const, path })), ...dirs.map((path) => ({ kind: 'folder' as const, path }))]
                .filter((s) => s.path.toLowerCase().includes(q))
                .sort((a, b) => Number(name(b.path).startsWith(q)) - Number(name(a.path).startsWith(q)) || a.path.length - b.path.length)
                .slice(0, 20)
        },
        branches: async (scope) => {
            const here = branchOf(scope)
            const others = (kept.sessions[scope.projectId] ?? []).map((s) => s.branch)
            return [...new Set([...BRANCHES, ...others])].map((name) => ({ name, current: name === here, worktree: name !== project(scope.projectId).branch && others.includes(name) }))
        },
        branch: async (scope, name, { create, worktree }) => {
            await wait(400)
            const on = session(scope)
            if (!on) throw new Error('This conversation has not started yet.')
            if (create) {
                const from = at(scope)
                // A worktree starts from what is committed; switching here takes the changes along.
                folders.set(`${scope.projectId}#${name}`, { base: { ...from.base }, now: worktree ? { ...from.base } : { ...from.now } })
            }
            on.branch = name
            on.worktree = worktree
            keep()
            changed(scope.projectId)
        },
        acceptSettings: async (scope, sha256) => {
            const text = at(scope).now['.vizier/settings.json'] ?? ''
            if (digest(text) !== sha256) throw new ChangedOnDisk('The settings changed again. Look at them before you accept.')
            accepted.add(`${scope.projectId}:${sha256}`)
            changed(scope.projectId)
        },
        approvals: async (scope) => approvals.get(scopeKey(scope)) ?? [],
        answer: async (scope, id, answer) => {
            await wait(250)
            const key = scopeKey(scope)
            const asked = approvals.get(key)?.find((a) => a.id === id)
            approvals.set(key, (approvals.get(key) ?? []).filter((a) => a.id !== id))
            tell({ type: 'approval', projectId: scope.projectId, topicId: scope.topicId })
            if (!asked || answer === 'deny') return
            const done: ProjectRun = { id: nanoid(6), by: 'agent', command: asked.target, state: 'done', exit_code: 0, output: ' 3 files changed, 42 insertions(+), 11 deletions(-)', truncated: false, duration_ms: 210 }
            runs.set(key, [...(runs.get(key) ?? []), done])
            tell({ type: 'run', projectId: scope.projectId, topicId: scope.topicId, run: done })
        },
        runs: async (scope) => runs.get(scopeKey(scope)) ?? [],
        run: async (scope, command) => {
            const key = scopeKey(scope)
            const started = Date.now()
            const made: ProjectRun = { id: nanoid(6), by: 'person', command, state: 'running', exit_code: null, output: '', truncated: false, duration_ms: null }
            const hold = (change: Partial<ProjectRun>) => {
                const all = runs.get(key) ?? []
                const next = { ...(all.find((r) => r.id === made.id) ?? made), ...change }
                runs.set(key, all.some((r) => r.id === made.id) ? all.map((r) => (r.id === made.id ? next : r)) : [...all, next])
                tell({ type: 'run', projectId: scope.projectId, topicId: scope.topicId, run: next })
                return next
            }
            const first = hold({})
            void (async () => {
                // `touch` stands in for an editor outside: what is open follows it.
                const touched = /^touch (\S+)$/.exec(command)?.[1]
                const folder = at(scope)
                if (touched) folder.now[touched] = `${folder.now[touched] ?? ''}// Edited outside at ${new Date().toLocaleTimeString()}\n`
                const { lines, code } = touched ? { lines: [], code: 0 } : output(command, folder, branchOf(scope), changedIn(folder))
                for (let i = 0; i < lines.length; i++) {
                    await wait(/^cargo/.test(command) ? 260 : 20)
                    if (runs.get(key)?.find((r) => r.id === made.id)?.state !== 'running') return
                    hold({ output: lines.slice(0, i + 1).join('\n') })
                }
                hold({ state: 'done', exit_code: code, duration_ms: Date.now() - started })
                if (touched) changed(scope.projectId, [touched])
            })()
            return first
        },
        stop: async (scope, id) => {
            const all = runs.get(scopeKey(scope)) ?? []
            const run = all.find((r) => r.id === id)
            if (!run || run.state !== 'running') return
            const next: ProjectRun = { ...run, state: 'interrupted' }
            runs.set(scopeKey(scope), all.map((r) => (r.id === id ? next : r)))
            tell({ type: 'run', projectId: scope.projectId, topicId: scope.topicId, run: next })
        },
        specs: async (scope) => specsIn(at(scope)),
        spec: async (scope, path) => specAt(at(scope), scopeKey(scope), path),
        confirm: async (scope, _path, requirement) => {
            const key = scopeKey(scope)
            const time = new Date().toLocaleTimeString([], { hour: '2-digit', minute: '2-digit' })
            standing.set(key, { ...(standing.get(key) ?? STANDING), [requirement]: { status: 'proven', why: `You confirmed it at ${time}.`, confirmable: false } })
            changed(scope.projectId)
        },
        skills: async () => [
            { name: 'release', description: 'Cut a release: changelog, version, tag' },
            { name: 'review', description: 'Review the changes against the project’s own rules' },
        ],
        page: async (_scope, url) => {
            await wait(500)
            if (!/^(https?:\/\/)?(localhost|127\.0\.0\.1)(:\d+)?(\/|$)/.test(url) || /:9(\/|$)/.test(url)) throw new Error('Nothing answers at that address.')
            return { url, ...PAGE }
        },
        subscribe: (listen) => {
            listeners.add(listen)
            return () => void listeners.delete(listen)
        },
    }
}
