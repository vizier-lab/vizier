// Sample projects, held in this browser: the screens can be tried without a desktop app behind them.
// Files, git, commands and settings are made up. The conversations are the agent's own and real.

import { nanoid } from 'nanoid'
import {
    isQuestions,
    isSpec,
    partOf,
    provenOf,
    scopeKey,
    sectionsOf,
    tableRows,
    worstOf,
    worstStatus,
    type ChangedFile,
    type Project,
    type ProjectApproval,
    type ProjectRun,
    type ProjectSession,
    type ProjectSpec,
    type Requirement,
    type Scope,
    type SettingsChange,
    type SpecDecision,
    type SpecDocument,
    type SpecMockup,
    type SpecStory,
    type SpecTask,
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

type Standing = Pick<Requirement, 'status' | 'why' | 'confirmable'>

/** Where the sample spec's scenarios stand, before anyone does anything. */
const STANDING: Record<string, Standing> = {
    'FR-001.1': { status: 'proven', why: '`cargo test -p vizier-core evicts_stalled_subscriber` ended with exit 0 at 11:52, on commit 4be1c07. Its files are unchanged since.', confirmable: false },
    'FR-002.1': { status: 'proven', why: 'You confirmed it at 11:58. Its files are unchanged since.', confirmable: false },
    'FR-003.1': { status: 'proven', why: '`cargo test -p vizier-http replays_missed` ended with exit 0 at 11:59, on commit 4be1c07. Its files are unchanged since.', confirmable: false },
    'FR-003.2': { status: 'waiting', why: 'This check is in words, and nobody has confirmed it yet.', confirmable: true },
    AD1: { status: 'proven', why: '`cargo test -p vizier-http replay_speed` ended with exit 0 at 11:40, on commit 4be1c07. Its files are unchanged since.', confirmable: false },
    'FR-004.1': { status: 'agreed', why: 'Its check has not run yet.', confirmable: false },
}

/** The decisions under `## Key decisions`, written as `/plan` writes them. */
function decisionsOf(body: string, answers: Record<string, 'approved' | 'asked'>, proof: (id: string, wrong: string) => SpecDecision['proof']): SpecDecision[] {
    return body
        .split(/^### /m)
        .slice(1)
        .map((block) => {
            const [, id = '', title = ''] = /^(AD\d+) - (.+)/.exec(block) ?? []
            const field = (name: string) => new RegExp(`^- ${name}: (.+)$`, 'm').exec(block)?.[1] ?? ''
            const options: SpecDecision['options'] = []
            for (const line of block.split('\n')) {
                const [, side, words] = /^ {4}- (Good|Bad): (.+)$/.exec(line) ?? []
                const name = /^ {2}- (.+)$/.exec(line)?.[1]
                if (side) options.at(-1)![side === 'Good' ? 'good' : 'bad'] = words
                else if (name) options.push({ name: name.replace(' (chosen)', '').replaceAll('**', ''), good: '', bad: '', chosen: name.endsWith('(chosen)') })
            }
            const sha256 = digest(block.trim())
            const wrong = field('Wrong if')
            return { id, title, serves: field('Serves').split(', '), options, why: field('Why'), cost: field('Costs us'), undo: field('To undo'), wrong, text: '', state: answers[`${id}:${sha256}`] ?? 'waiting', changed: false, sha256, proof: proof(id, wrong) }
        })
}

/** What of a spec the desktop app reads, near enough to try the screens with. */
export function readSpec(path: string, files: Record<string, string>, standing: Record<string, Standing>, answers: Record<string, 'approved' | 'asked'>): ProjectSpec {
    const folder = path.endsWith('/spec.md') ? path.slice(0, -'spec.md'.length) : ''
    const { title, lead, sections } = sectionsOf(files[path])
    const plan = folder ? files[`${folder}plan.md`] : undefined
    const table = (name: string) => tableRows(sectionsOf(plan ?? '').sections.find((s) => s.heading === name)?.body ?? '')
    const checks = Object.fromEntries(table('Checks').map(([id, how = '']) => [id, { text: how.replace(/^`|`$|^Person: /g, ''), command: how.startsWith('`') }]))
    const agreed = /^Status: *agreed/im.test(lead)
    const point = (id: string, text: string) => ({ id, text, check: checks[id], ...(standing[id] ?? { status: agreed ? ('agreed' as const) : ('draft' as const), why: checks[id] ? 'Its check has not run yet.' : 'No check is written for it.', confirmable: agreed && !checks[id]?.command }) })

    const requirements: Requirement[] = []
    const mockups: SpecMockup[] = []
    const stories: SpecStory[] = []
    const questions: ProjectSpec['questions'] = []
    const rest: ProjectSpec['sections'] = []
    for (const { heading, body } of [{ heading: '', body: lead }, ...sections]) {
        const [, id, name, priority] = /^(US\d+) - (.+?)(?: \((P\d)\))?$/.exec(heading) ?? []
        const words: string[] = []
        for (const line of body.split('\n')) {
            const last = requirements.at(-1)
            const found = /^- \*\*((?:FR|SC)-\d+)\*\*: (.+)$/.exec(line)
            const scenario = /^ +\d+\. (.+)$/.exec(line)?.[1]
            const question = /^- \*\*(Q\d+)\*\*(?: \[([^\]]+)\])?: (.+)$/.exec(line)
            const mockup = /^Mockup: \[(.+)\]\((.+)\)$/.exec(line)
            if (found) requirements.push({ ...point(found[1], found[2]), story: id, scenarios: [], files: table('What changes').flatMap(([file, , serves = '']) => (serves.includes(found[1]) ? [file.replaceAll('`', '')] : [])) })
            else if (scenario && last) last.scenarios.push(point(`${last.id}.${last.scenarios.length + 1}`, scenario))
            else if (question) questions.push({ id: question[1], requirement: question[2], text: question[3] })
            else if (mockup) {
                const [, name, target] = mockup
                const at = /^https?:/.test(target) ? undefined : folder + target
                const sha256 = digest(at ? (files[at] ?? '') : target)
                mockups.push({ story: id, name, target, path: at, sha256, state: at && !(at in files) ? 'missing' : (answers[`${target}:${sha256}`] ?? 'waiting'), changed: false })
            } else if (!/^Status:/.test(line)) words.push(line)
        }
        const text = words.join('\n').trim()
        if (id) stories.push({ id, title: name, priority, text })
        else if (!heading) rest.unshift({ heading, body: text })
        else if (text || (isQuestions(heading) && questions.length)) rest.push({ heading, body: text })
    }
    for (const r of requirements.filter((r) => r.scenarios.length)) {
        const status = worstStatus(r.scenarios)!
        const proven = r.scenarios.filter((s) => s.status === 'proven').length
        Object.assign(r, { status: proven && status === 'agreed' ? 'building' : status, why: `${proven} of ${r.scenarios.length} scenarios proven.`, confirmable: false, check: undefined })
    }
    const decisions = decisionsOf(sectionsOf(plan ?? '').sections.find((s) => s.heading === 'Key decisions')?.body ?? '', answers, (id, wrong) => ({ ...point(id, wrong), failed: standing[id]?.status === 'broken' }))
    let group: string | undefined
    const tasks = (files[`${folder}tasks.md`] ?? '').split('\n').flatMap((line): SpecTask[] => {
        if (line.startsWith('## ')) group = line.slice(3)
        const [, box, id, parallel, requirement, text] = /^- \[( |x)\] (\S+) (\[P\] )?(?:\[((?:FR|SC)-\d+|AD\d+)\] )?(.+)$/.exec(line) ?? []
        return id ? [{ id, text, done: box === 'x', parallel: !!parallel, requirement, group }] : []
    })
    const documents = Object.keys(files).flatMap((file): SpecDocument[] => {
        const kind = folder && file.startsWith(folder) ? partOf(file) : null
        const read = sectionsOf(files[file])
        return kind ? [{ kind, path: file, title: read.title, outline: read.sections.map((s) => s.heading) }] : []
    })
    return {
        path,
        title,
        summary: rest[0].body,
        agreed,
        stories,
        mockups,
        decisions,
        requirements,
        questions,
        to_settle: [
            ...questions.map((q) => ({ kind: 'question' as const, id: q.id, text: q.text })),
            ...requirements.filter((r) => !r.scenarios.length && !r.id.startsWith('SC-')).map((r) => ({ kind: 'scenario' as const, id: r.id, text: 'Has no scenario, so nobody can tell when it’s met.' })),
            ...mockups.filter((m) => m.state !== 'approved').map((m) => ({ kind: 'mockup' as const, id: m.target, text: `The mockup “${m.name}” isn’t approved.` })),
        ],
        gaps: plan ? requirements.flatMap((r) => (r.scenarios.length ? r.scenarios : [r])).filter((p) => !p.check).map((p) => ({ kind: 'check', id: p.id, text: 'No check says how to prove it.' })) : [],
        sections: rest.slice(1),
        tasks,
        documents,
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

/** As the app adds it to a framed page: see `frame.rs`. */
const ROOM = "<script>addEventListener('message',function(e){if(e.source===parent&&e.data&&e.data.vizierRoom>=0)document.documentElement.style.paddingBottom=e.data.vizierRoom+'px'})</script>"

export function mockProjects(): ProjectTransport {
    const kept = read<Kept>(KEY, { projects: [], sessions: {} })
    const keep = () => write(KEY, kept)
    const folders = new Map<string, Folder>()
    const approvals = new Map<string, ProjectApproval[]>()
    const runs = new Map<string, ProjectRun[]>()
    const standing = new Map<string, Record<string, Standing>>()
    /** What was said of each mockup and decision as it was. */
    const answers: Record<string, 'approved' | 'asked'> = {}
    const notes: Record<string, string | undefined> = {}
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

    const specsIn = (folder: Folder) => Object.keys(folder.now).filter(isSpec).sort().reverse()
    const specAt = (folder: Folder, key: string, path: string) => {
        if (!(path in folder.now)) throw new Error('This spec is not there any more.')
        const spec = readSpec(path, folder.now, standing.get(key) ?? STANDING, answers)
        return { ...spec, decisions: spec.decisions.map((d) => ({ ...d, note: notes[`${d.id}:${d.sha256}`] })) }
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
            approvals.set(`${id}/${topic}`, [{ id: nanoid(6), kind: 'commit', target: 'git commit -m "fix(stream): evict lagged subscribers"', intent: 'Keep the fix for slow subscribers', reason: 'Commits ask under balanced.', rule: 'commit' }])
        },
        endSession: async (id, topic) => {
            kept.sessions[id] = (kept.sessions[id] ?? []).filter((s) => s.topic !== topic)
            keep()
        },
        state: async (scope) => {
            const folder = at(scope)
            const { preset, change } = settingsOf(scope.projectId, folder)
            return { branch: branchOf(scope), worktree: !!session(scope)?.worktree, changed: changedIn(folder), preset, presets: ['cautious', 'balanced', 'auto', 'free'], settings: change, instructions: ['AGENTS.md', 'CLAUDE.md'].filter((p) => p in folder.now) }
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
        choosePreset: async (scope, preset) => {
            const text = `${JSON.stringify({ permissions: { preset } }, null, 2)}\n`
            at(scope).now['.vizier/settings.json'] = text
            accepted.add(`${scope.projectId}:${digest(text)}`)
            changed(scope.projectId, ['.vizier/settings.json'])
        },
        // Nothing is called here, so there was nothing to review.
        reviews: async () => [],
        overrule: async () => {},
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
        agree: async (scope, path) => {
            const { now } = at(scope)
            now[path] = now[path].replace('Status: Draft', 'Status: Agreed')
            changed(scope.projectId, [path])
        },
        answerMockup: async (scope, _path, { target, sha256 }, note) => {
            answers[`${target}:${sha256}`] = note ? 'asked' : 'approved'
            changed(scope.projectId)
        },
        answerDecision: async (scope, _path, { id, sha256 }, note) => {
            answers[`${id}:${sha256}`] = note ? 'asked' : 'approved'
            notes[`${id}:${sha256}`] = note
            changed(scope.projectId)
        },
        // No file beside it loads here, and nothing from outside does.
        openOutside: async () => {},
        reveal: async () => {},
        address: async (_scope, path) => `http://localhost:3000/${path}`,
        frame: async (scope, path) => {
            const policy = "default-src 'none'; script-src 'unsafe-inline'; style-src 'unsafe-inline'; img-src data:"
            return `data:text/html;charset=utf-8,${encodeURIComponent(`<meta http-equiv="Content-Security-Policy" content="${policy}">${at(scope).now[path] ?? ''}${ROOM}`)}`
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
