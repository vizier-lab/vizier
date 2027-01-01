// @vitest-environment happy-dom
import { act } from 'react'
import { createRoot, type Root } from 'react-dom/client'
import { afterEach, beforeEach, expect, it, vi } from 'vitest'

const undo = vi.hoisted(() => vi.fn())
const connect = vi.hoisted(() => vi.fn())
vi.mock('../../stores/connection', async (original) => ({ ...(await original<object>()), useConnection: { getState: () => ({ open: connect, close: vi.fn(), send: () => true }), subscribe: () => () => {} } }))
vi.mock('../../stores/projects', async (original) => ({
    ...(await original<object>()),
    projectHost: async () => ({ startSession: async () => {} }),
    useProjects: { getState: () => ({ watch: () => () => {} }) },
}))
vi.mock('../../lib/clientTools/project', async () => {
    const { whenClosed } = await import('../../stores/turns')
    return { offerProjectTools: ({ agentId, topicId }: { agentId: string; topicId: string }) => ({ offered: Promise.resolve(), stop: () => whenClosed(agentId, topicId, undo) }) }
})
vi.mock('../../api/endpoints/chat', async (original) => ({
    ...(await original<object>()),
    topicDetail: async () => ({}),
    topicFiles: async () => ({ items: [] }),
    topicHistory: async () => [],
    topicPrompts: async () => [],
    topicDetachedScripts: async () => [],
    topicSubagents: async () => [],
}))

import { useTurns } from '../../stores/turns'
import { useProjectConversation } from './useProjectConversation'

const scopes = ['t', 'u'].map((topicId) => ({ agentId: 'oz', projectId: 'p', topicId }))
function Page({ at }: { at: number }) {
    return <p>{String(useProjectConversation(scopes[at]))}</p>
}
let root: Root
const show = (at: number) => act(async () => root.render(<Page at={at} />))
const working = () =>
    act(async () => {
        useTurns.setState((s) => ({ topics: { ...s.topics, 'oz/t': { ...s.topics['oz/t'], phase: 'thinking' } } }))
    })
const reply = () => act(async () => connect.mock.calls[0][2].onFrame({ timestamp: new Date().toISOString(), content: { message: { content: 'done' } } }))

beforeEach(async () => {
    ;(globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true
    vi.clearAllMocks()
    useTurns.setState({ topics: {}, meta: {} })
    root = createRoot(document.body.appendChild(document.createElement('div')))
    await show(0)
    expect(document.body.textContent).toBe('true')
})
afterEach(() => document.body.replaceChildren())

it.each([
    ['another page', () => act(async () => root.unmount())],
    ['another conversation of the project', () => show(1)],
])('keeps the tools of a turn that runs on after going to %s', async (_, leave) => {
    await working()
    await leave()
    expect(undo).not.toHaveBeenCalled()
    await reply()
    expect(undo).toHaveBeenCalledOnce()
})

it('lets the tools go at once when nothing runs', async () => {
    await act(async () => root.unmount())
    expect(undo).toHaveBeenCalledOnce()
})
