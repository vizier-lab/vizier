import { beforeEach, describe, expect, it, vi } from 'vitest'
import { scopeKey, type Scope } from '../lib/projects'
import { ChangedOnDisk, setProjectHost, useProjects, viewOf, type ProjectTransport } from './projects'
import { diffRows, marksOf, mockProjects } from './projectsMock'

vi.mock('../api/endpoints/chat', () => ({ sideChannel: (name: string) => `vizier-webui-${name}`, listTopics: async () => [{ topic_id: 't1', title: 'Survive dropped clients' }] }))

let host: ProjectTransport
let scope: Scope

const settled = () => new Promise((done) => setTimeout(done, 20))
const held = () => useProjects.getState().workspaces[scopeKey(scope)]

beforeEach(async () => {
    host = mockProjects()
    setProjectHost(host)
    useProjects.setState({ available: true, projects: {}, sessions: {}, workspaces: {}, views: {}, edits: {}, pointAt: {}, expanded: [] })
    const project = await useProjects.getState().open('linus', '~/projects/vizier')
    scope = { agentId: 'linus', projectId: project.id, topicId: 't1' }
    await host.startSession(project.id, 't1')
})

describe('open projects', () => {
    it('are named after their folder, and one folder is opened once', async () => {
        const again = await useProjects.getState().open('linus', '~/projects/vizier/')
        expect(useProjects.getState().projects.linus.map((p) => p.name)).toEqual(['vizier'])
        expect(again.id).toBe(scope.projectId)
        await expect(host.open('linus', 'vizier')).rejects.toThrow(/whole path/)
    })

    it('are kept per agent, and gone once closed', async () => {
        await useProjects.getState().load('ada')
        expect(useProjects.getState().projects.ada).toEqual([])
        await useProjects.getState().close(useProjects.getState().projects.linus[0])
        expect(useProjects.getState().projects.linus).toEqual([])
    })
})

describe('a conversation’s folder', () => {
    it('is read, and read again when something in it changes', async () => {
        const stop = useProjects.getState().watch(scope)
        await settled()
        expect(held().state?.changed.map((f) => [f.path.split('/').at(-1), f.kind])).toContainEqual(['stream.rs', 'mod'])
        const { version } = held()
        const file = await host.file(scope, 'README.md')
        await host.save(scope, 'README.md', 'new\n', file.sha256)
        await settled()
        expect(held().version).toBeGreaterThan(version)
        expect(held().state?.changed.some((f) => f.path === 'README.md')).toBe(true)
        stop()
    })

    it('lists its conversations by the names they have with the agent', async () => {
        await useProjects.getState().refreshSessions(scope.projectId)
        expect(useProjects.getState().sessions[scope.projectId]).toMatchObject([{ topic_id: 't1', title: 'Survive dropped clients', proven: { done: 2, total: 4 } }])
    })

    it('refuses to save over a change made elsewhere', async () => {
        const file = await host.file(scope, 'README.md')
        await host.save(scope, 'README.md', 'theirs\n', file.sha256)
        await expect(host.save(scope, 'README.md', 'mine\n', file.sha256)).rejects.toBeInstanceOf(ChangedOnDisk)
    })

    it('holds a request until it is answered', async () => {
        const stop = useProjects.getState().watch(scope)
        await settled()
        const [asked] = held().approvals
        await host.answer(scope, asked.id, 'once')
        await settled()
        expect(held().approvals).toEqual([])
        expect(held().runs.map((r) => r.command)).toEqual([asked.target])
        stop()
    })

    it('says its settings ask for more only until they are accepted', async () => {
        const { settings } = await host.state(scope)
        expect(settings?.widens).toEqual(['Allows shell:cargo * without asking'])
        await host.acceptSettings(scope, settings!.sha256)
        expect((await host.state(scope)).settings).toBeNull()
    })

    it('reads a spec with what each requirement rests on', async () => {
        const [path] = await host.specs(scope)
        const spec = await host.spec(scope, path)
        expect(spec.requirements.map((r) => r.status)).toEqual(['proven', 'proven', 'waiting', 'agreed'])
        expect(spec.requirements[0].check).toEqual({ text: 'cargo test -p vizier-core evicts_stalled_subscriber', command: true })
        expect(spec.tasks.map((t) => t.done)).toEqual([true, true, false, false])
        await host.confirm(scope, path, 'R3')
        expect((await host.spec(scope, path)).requirements[2].status).toBe('proven')
    })
})

describe('the workspace as it was left', () => {
    it('is kept per conversation', () => {
        const { show, view } = useProjects.getState()
        show(scope, 'src/a.rs')
        view(scope, { side: 'files' })
        const { views } = useProjects.getState()
        expect(viewOf(views, scopeKey(scope))).toMatchObject({ main: 'review', side: 'files', review: { active: 'src/a.rs' } })
        expect(viewOf(views, `${scope.projectId}/other`)).toMatchObject({ main: 'chat', review: { files: [] } })
    })

    it('points at a quote’s lines in the file, not in its diff', () => {
        const { show, setMode } = useProjects.getState()
        show(scope, 'src/a.rs')
        setMode(scope, 'src/a.rs', 'diff')
        show(scope, 'src/a.rs', { lines: [3, 4] })
        const { views, pointAt } = useProjects.getState()
        expect(viewOf(views, scopeKey(scope)).review.files).toEqual([{ path: 'src/a.rs', mode: 'file' }])
        expect(pointAt[scopeKey(scope)]).toMatchObject({ path: 'src/a.rs', lines: [3, 4] })
    })
})

it('marks lines that replace others as changed', () => {
    expect(marksOf(diffRows('a\nb\nc\n', 'a\nB\nc\nd\n'))).toEqual({ 2: 'mod', 4: 'add' })
    expect(marksOf(diffRows('a\nb\nc\n', 'a\nc\n'))).toEqual({ 2: 'del' })
})
