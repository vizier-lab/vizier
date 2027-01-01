// @vitest-environment happy-dom
import { act } from 'react'
import { createRoot } from 'react-dom/client'
import { MemoryRouter, useLocation } from 'react-router'
import { expect, it, vi } from 'vitest'
import { useProjects } from '../../stores/projects'
import { ProjectSidebar } from './ProjectSidebar'

const Here = () => <output>{JSON.stringify(useLocation().state)}</output>

it('starts a conversation on no branch where the folder has no git', async () => {
    ;(globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true
    const project = (id: string, branch: string | null) => ({ id, agent_id: 'oz', name: id, folder: `/${id}`, branch })
    useProjects.setState({ projects: { oz: [project('plain', null), project('git', 'main')] }, sessions: {}, expanded: ['plain', 'git'], load: vi.fn(async () => {}) } as never)
    const host = document.body.appendChild(document.createElement('div'))
    const root = createRoot(host)
    await act(async () => root.render(<MemoryRouter><ProjectSidebar agentId="oz" /><Here /></MemoryRouter>))
    const start = async (name: string) => {
        await act(async () => host.querySelector<HTMLButtonElement>(`[aria-label="${name}"]`)!.click())
        return JSON.parse(host.querySelector('output')!.textContent!) as object
    }
    expect(host.textContent).toContain('No branch')
    expect(await start('New conversation')).toEqual({})
    expect(await start('New conversation on main')).toEqual({ branch: 'main' })
    act(() => root.unmount())
})
