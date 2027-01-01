// @vitest-environment happy-dom
import { act } from 'react'
import { createRoot, type Root } from 'react-dom/client'
import { afterEach, beforeEach, expect, it, vi } from 'vitest'

const host = vi.hoisted(() => ({ overrule: vi.fn(async () => {}) }))
vi.mock('../../stores/projects', async (original) => ({ ...(await original<object>()), projectHost: async () => host }))

import type { ClientCallView } from '../../api/frames'
import { scopeKey, type ProjectReview } from '../../lib/projects'
import { NO_WORKSPACE, useProjects } from '../../stores/projects'
import { ReviewedCalls } from './ReviewedCalls'
import { WorkspaceContext } from './workspace'

const scope = { agentId: 'oz', projectId: 'p', topicId: 't' }
const review = (n: number, outcome: ProjectReview['outcome'] = 'allowed'): ProjectReview => ({ id: `v${n}`, call_id: `c${n}`, kind: 'shell', target: `cmd ${n}`, outcome, reason: `Why ${n}.` })
let root: Root
const show = async (reviews: ProjectReview[], calls: number[]) => {
    useProjects.setState({ workspaces: { [scopeKey(scope)]: { ...NO_WORKSPACE, reviews } } })
    await act(async () =>
        root.render(
            <WorkspaceContext.Provider value={{ scope, agentName: 'Oz' }}>
                <ReviewedCalls calls={calls.map((n) => ({ callId: `c${n}` }) as ClientCallView)} />
            </WorkspaceContext.Provider>
        )
    )
}
const button = (words: string) => [...document.querySelectorAll('button')].find((b) => b.textContent?.includes(words))
beforeEach(() => {
    ;(globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true
    vi.clearAllMocks()
    root = createRoot(document.body.appendChild(document.createElement('div')))
})
afterEach(() => {
    act(() => root.unmount())
    document.body.replaceChildren()
})

it('says nothing of calls that were not reviewed', async () => {
    await show([review(1)], [2])
    expect(document.body.textContent).toBe('')
})

it('keeps what was turned back in sight and folds the rest', async () => {
    await show([review(1, 'refused'), ...[2, 3, 4, 5, 6, 7].map((n) => review(n))], [1, 2, 3, 4, 5, 6, 7])
    expect(button('cmd 1')).toBeTruthy()
    expect(button('cmd 2')).toBeUndefined()
    await act(async () => button('2 more reviewed')!.click())
    expect(button('cmd 2')).toBeTruthy()
})

it('allows once what was turned back', async () => {
    await show([review(1, 'refused'), review(2)], [1, 2])
    await act(async () => button('cmd 2')!.click())
    expect(button('Allow once')).toBeUndefined()
    await act(async () => button('cmd 1')!.click())
    await act(async () => button('Allow once')!.click())
    expect(host.overrule).toHaveBeenCalledWith(scope, 'v1')
})
