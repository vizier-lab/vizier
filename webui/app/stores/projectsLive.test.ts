import { beforeEach, expect, it, vi } from 'vitest'

const api = vi.hoisted(() => ({ get: vi.fn(), post: vi.fn(), put: vi.fn(), patch: vi.fn(), delete: vi.fn() }))
vi.mock('../api/client', async (original) => ({ ...(await original<typeof import('../api/client')>()), api }))
const { ApiError } = await import('../api/client')
const { liveProjects } = await import('./projectsLive')
const { ChangedOnDisk } = await import('./projects')
const { useTurns } = await import('./turns')
const { emptyTopic } = await import('../lib/frames')

const host = liveProjects()
const scope = { agentId: 'a', projectId: 'p/1', topicId: 't' }
const turning = (topic: string) => useTurns.setState({ topics: { [`a/${topic}`]: { ...emptyTopic(), phase: 'thinking' } as never } })

beforeEach(() => {
    vi.resetAllMocks()
    useTurns.setState({ topics: {} })
})

it('names the conversation and the path in the address', async () => {
    await host.file(scope, 'src/a b.ts')
    expect(api.get).toHaveBeenCalledWith('/projects/p%2F1/file?session=t&path=src%2Fa+b.ts')
})

it('tells a file that changed on disk from any other failure', async () => {
    api.put.mockRejectedValueOnce(new ApiError(409, 'changed_on_disk', 'It changed.')).mockRejectedValueOnce(new ApiError(500, undefined, 'No.'))
    await expect(host.save(scope, 'a', 'x', 's')).rejects.toBeInstanceOf(ChangedOnDisk)
    await expect(host.save(scope, 'a', 'x', 's')).rejects.not.toBeInstanceOf(ChangedOnDisk)
})

it('starts a turn for an answer only when the call that asked is over', async () => {
    const clientEvent = vi.fn()
    useTurns.setState({ clientEvent })
    api.post.mockResolvedValueOnce({ resume: null }).mockResolvedValueOnce({ resume: { call_id: 'c1', text: 'Go on.' } })
    await host.answer(scope, 'x', 'once')
    expect(clientEvent).not.toHaveBeenCalled()
    await host.answer(scope, 'x', 'once')
    expect(clientEvent).toHaveBeenCalledWith('a', 't', 'Go on.', undefined, 'c1')
    api.post.mockResolvedValueOnce({ resume: { call_id: 'c2', text: 'Again.' } })
    await host.overrule(scope, 'v/1')
    expect(api.post).toHaveBeenLastCalledWith('/projects/p%2F1/reviews/v%2F1/allow?session=t')
    expect(clientEvent).toHaveBeenLastCalledWith('a', 't', 'Again.', undefined, 'c2')
})

it('leaves the files of an agent at work alone', async () => {
    const sessions = [{ topic_id: 't', branch: 'main', worktree: false }, { topic_id: 'u', branch: 'main', worktree: false }]
    api.get.mockResolvedValue(sessions)
    turning('u')
    await expect(host.branch(scope, 'x', { create: true, worktree: false })).rejects.toThrow('working in this folder')
    // In a folder of its own it changes nothing for the other one.
    await host.branch(scope, 'x', { create: true, worktree: true })
    turning('t')
    await expect(host.branch(scope, 'x', { create: true, worktree: true })).rejects.toThrow('working')
    expect(api.post).toHaveBeenCalledTimes(1)
})

it('answers a mockup for the page that was on screen', async () => {
    await host.answerMockup(scope, 'specs/a/spec.md', { target: 'mockups/a.html', sha256: 'seen' } as never, 'Bigger.')
    expect(api.post).toHaveBeenCalledWith('/projects/p%2F1/spec/mockup?session=t', { path: 'specs/a/spec.md', target: 'mockups/a.html', sha256: 'seen', note: 'Bigger.' })
})

it('answers a decision for the words that were read', async () => {
    await host.answerDecision(scope, 'specs/a/spec.md', { id: 'AD1', sha256: 'seen' })
    expect(api.post).toHaveBeenCalledWith('/projects/p%2F1/spec/decision?session=t', { path: 'specs/a/spec.md', decision: 'AD1', sha256: 'seen', note: undefined })
})

it('says so where a page cannot be shown', async () => {
    api.post.mockResolvedValueOnce({ ticket: 'k' })
    await expect(host.frame(scope, 'a.html')).rejects.toThrow('can’t show the page')
})
