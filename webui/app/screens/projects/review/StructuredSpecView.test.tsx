// @vitest-environment happy-dom
import { act } from 'react'
import { createRoot } from 'react-dom/client'
import { expect, it, vi } from 'vitest'

const spec = {
    path: 'specs/001-a/spec.md', title: 'A', summary: '', agreed: false, stories: [], mockups: [], decisions: [], requirements: [], gaps: [], tasks: [], documents: [],
    questions: [{ id: 'Q1', text: 'How much tilt?', requirement: 'FR-002' }],
    to_settle: [{ kind: 'question', id: 'Q1', text: 'How much tilt?' }],
    sections: [{ heading: 'Edge cases', body: 'Two tabs.' }, { heading: 'Open questions', body: '' }],
}
vi.mock('../useSpec', async (original) => ({ ...(await original<object>()), useSpec: () => ({ value: spec }) }))

import { useProjects } from '../../../stores/projects'
import { WorkspaceContext } from '../workspace'
import { StructuredSpecView } from './StructuredSpecView'

it('shows the open questions in their place, and goes to one from what is left to settle', async () => {
    ;(globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true
    const show = vi.fn()
    useProjects.setState({ show })
    const scope = { agentId: 'oz', projectId: 'p', topicId: 't' }
    const host = document.body.appendChild(document.createElement('div'))
    const root = createRoot(host)
    await act(async () => root.render(<WorkspaceContext.Provider value={{ scope, agentName: 'Oz' }}><StructuredSpecView path={spec.path} onReady={() => {}} /></WorkspaceContext.Provider>))
    expect(host.querySelector('[data-heading="Open questions"] [data-requirement="Q1"]')?.textContent).toContain('How much tilt?')
    const look = [...host.querySelectorAll('button')].find((b) => b.textContent === 'Look')!
    await act(async () => look.click())
    expect(show).toHaveBeenCalledWith(scope, spec.path, { requirement: 'Q1' })
    act(() => root.unmount())
})
