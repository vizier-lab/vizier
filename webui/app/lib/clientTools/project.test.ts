import { beforeEach, describe, expect, it, vi } from 'vitest'
import { setProjectHost, type ProjectEvent, type ProjectTransport } from '../../stores/projects'

const projects = vi.hoisted(() => ({ tools: vi.fn(), call: vi.fn(), cancel: vi.fn(async () => {}) }))
vi.mock('../../api/transport', async (original) => {
    const real = await original<typeof import('../../api/transport')>()
    return { ...real, transport: { ...real.transport, desktop: { projects } } }
})
const { offerProjectTools } = await import('./project')
const { declaredClientTools, deviceTools, handleClientCall, remoteTools } = await import('../clientTools')
const { topicNotes } = await import('../topicNotes')

const scope = { agentId: 'a', projectId: 'p', topicId: 't' }
const declared = (...names: string[]) => ({
    tools: names.map((name) => ({ name, category: 'project', description: name, input_schema: { type: 'object' }, timeout_secs: 600 })),
    category: { name: 'project', description: 'The project' },
    notes: names.map((n) => `has ${n}`),
})
const names = (topic: string) => declaredClientTools(topic).client_tools.map((t) => t.name)

let tell: (event: ProjectEvent) => void
beforeEach(() => {
    vi.clearAllMocks()
    setProjectHost({ subscribe: (listen: (e: ProjectEvent) => void) => ((tell = listen), () => {}) } as unknown as ProjectTransport)
})

describe("a project's tools", () => {
    it('are offered on its conversation only, follow the folder and go with the page', async () => {
        projects.tools.mockResolvedValueOnce(declared('read_file', 'propose_spec')).mockResolvedValueOnce(declared('read_file'))
        const { offered, stop } = offerProjectTools(scope)
        await offered
        expect(names('a/t')).toEqual(['read_file', 'propose_spec'])
        expect(names('a/other')).toEqual([])
        expect(topicNotes('a/t')).toEqual(['has read_file', 'has propose_spec'])
        tell({ type: 'changed', projectId: 'another', paths: [] })
        tell({ type: 'changed', projectId: 'p', paths: [] })
        await vi.waitFor(() => expect(names('a/t')).toEqual(['read_file']))
        expect(projects.tools).toHaveBeenCalledTimes(2)
        stop()
        expect(names('a/t')).toEqual([])
        expect(topicNotes('a/t')).toEqual([])
    })

    it('are lent to other devices with that conversation, and no other', async () => {
        projects.tools.mockResolvedValue(declared('read_file'))
        const { offered, stop } = offerProjectTools(scope)
        await offered
        expect(remoteTools('a', 'a/t').lends).toEqual(['Project files and commands'])
        expect(remoteTools('a', 'a/u').lends).toEqual([])
        expect(deviceTools('a', 'a/t')).toEqual([{ label: 'Project files and commands', remote: true }])
        stop()
    })

    it('run in the app, which hears when nobody waits any more', async () => {
        projects.tools.mockResolvedValue(declared('read_file'))
        const { offered, stop } = offerProjectTools(scope)
        await offered
        const ended = new AbortController()
        let done = (_: unknown) => {}
        projects.call.mockReturnValue(new Promise((resolve) => (done = resolve)))
        const answer = handleClientCall(
            { category: 'project', tool: 'read_file', arguments: { path: 'x' }, call_id: 'c1' } as never,
            { callId: 'c1', agentId: 'a', topicId: 't', signal: ended.signal, sendEvent: () => {}, saveState: () => {} }
        )
        ended.abort()
        done({ status: 'needs_approval' })
        expect(await answer).toEqual({ ok: { status: 'needs_approval' } })
        expect(projects.call).toHaveBeenCalledWith({ projectId: 'p', topicId: 't', callId: 'c1', tool: 'read_file', args: { path: 'x' } })
        expect(projects.cancel).toHaveBeenCalledWith('c1')
        stop()
    })
})
