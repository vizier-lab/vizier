// @vitest-environment happy-dom
import { act } from 'react'
import { createRoot, type Root } from 'react-dom/client'
import { afterEach, beforeEach, expect, it, vi } from 'vitest'

const host = vi.hoisted(() => ({
    tree: vi.fn(async () => [
        { name: 'src', path: 'src', kind: 'folder' },
        { name: 'index.html', path: 'index.html', kind: 'file' },
        { name: 'a.ts', path: 'a.ts', kind: 'file' },
    ]),
    address: vi.fn(async () => 'http://vizier-page.localhost/k/index.html'),
    openOutside: vi.fn(async () => {}),
    reveal: vi.fn(async () => {}),
}))
vi.mock('../../api/transport', async (original) => ({ ...(await original<object>()), transport: { assetUrl: (p: string) => p, desktop: { browser: {} } } }))
vi.mock('../../stores/projects', async (original) => ({ ...(await original<object>()), projectHost: async () => host }))

import { useProjects } from '../../stores/projects'
import { FilesSideTab } from './FilesSideTab'
import { WorkspaceContext } from './workspace'

const scope = { agentId: 'oz', projectId: 'p', topicId: 't' }
let root: Root
beforeEach(async () => {
    ;(globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true
    vi.clearAllMocks()
    const box = document.body.appendChild(document.createElement('div'))
    root = createRoot(box)
    await act(async () => root.render(<WorkspaceContext.Provider value={{ scope, agentName: 'Oz' }}><FilesSideTab /></WorkspaceContext.Provider>))
})
afterEach(() => {
    act(() => root.unmount())
    document.body.replaceChildren()
})
const items = () => [...document.querySelectorAll('[role="menuitem"]')].map((i) => i.textContent)
const menuOf = (name: string) =>
    act(async () => void [...document.querySelectorAll('[role="treeitem"]')].find((r) => r.textContent?.includes(name))!.dispatchEvent(new MouseEvent('contextmenu', { bubbles: true, cancelable: true, clientX: 9, clientY: 9 })))
const choose = (name: string) => act(async () => [...document.querySelectorAll<HTMLButtonElement>('[role="menuitem"]')].find((i) => i.textContent?.startsWith(name))!.click())

it('offers what fits the file that was right-clicked', async () => {
    await menuOf('index.html')
    expect(items().slice(0, 4)).toEqual(['Open', 'Open in Browser tab', 'Open in system browser', 'Copy path'])
    await menuOf('a.ts')
    expect(items().slice(0, 2)).toEqual(['Open', 'Copy path'])
    await menuOf('src')
    expect(items()).toHaveLength(2)
    await choose('Show in')
    expect(host.reveal).toHaveBeenCalledWith(scope, 'src')
    expect(items()).toEqual([])
})

it('opens a page in either browser', async () => {
    const openPage = vi.fn()
    useProjects.setState({ openPage })
    await menuOf('index.html')
    await choose('Open in system browser')
    expect(host.openOutside).toHaveBeenCalledWith(scope, 'index.html')
    await menuOf('index.html')
    await choose('Open in Browser tab')
    expect(openPage).toHaveBeenCalledWith(scope, 'http://vizier-page.localhost/k/index.html')
})
