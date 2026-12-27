// @vitest-environment happy-dom
import { act } from 'react'
import { createRoot, type Root } from 'react-dom/client'
import { MemoryRouter, useLocation } from 'react-router'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { ACTIONS } from '../lib/shortcuts/actions'
import { offerOf, useAction } from '../stores/actions'
import { useAgents } from '../stores/agents'
import { useNav } from '../stores/nav'
import { useOmnisearch } from '../stores/omnisearch'
import { useSession } from '../stores/session'
import { useShortcuts } from '../stores/shortcuts'
import { useAppActions } from './useAppActions'

vi.mock('../api/transport', () => ({ isDesktop: false, transport: { authMode: 'http' }, transportReady: Promise.resolve() }))

let host: HTMLDivElement
let root: Root
let address = ''
const save = vi.fn()
const stop = vi.fn()

function Page({ agentId, saves, mobile = false }: { agentId?: string; saves?: boolean; mobile?: boolean }) {
    const at = useLocation()
    address = at.pathname + at.search
    useAppActions({ agentId, view: agentId ? 'agent' : 'bare', mobile })
    useAction('save', !!saves && { run: save })
    useAction('stop', !!saves && { run: stop })
    return <textarea />
}

const show = (props: Parameters<typeof Page>[0] = {}) =>
    act(() =>
        root.render(
            <MemoryRouter initialEntries={['/']}>
                <Page {...props} />
            </MemoryRouter>
        )
    )
const offered = () => ACTIONS.filter((a) => a.icon && offerOf(a.id)).map((a) => a.id)
function press(key: string, held: KeyboardEventInit = {}, target: EventTarget = document.body) {
    const e = new KeyboardEvent('keydown', { key, bubbles: true, cancelable: true, ...held })
    act(() => void target.dispatchEvent(e))
    return e
}

beforeEach(() => {
    ;(globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true
    save.mockReset()
    stop.mockReset()
    useShortcuts.setState({ changed: {} })
    useNav.setState({ sidebarCollapsed: false })
    useSession.setState({ can: () => false })
    useAgents.setState({ agents: [{ agent_id: 'pele', name: 'Pele', access: { level: 'custom', actions: ['chat', 'manage_tasks'] } }], health: {} })
    host = document.body.appendChild(document.createElement('div'))
    root = createRoot(host)
})
afterEach(() => {
    act(() => {
        useOmnisearch.getState().setOpen(false)
        root.unmount()
    })
    host.remove()
})

describe('what can be done', () => {
    it('leaves out what the role, the agent’s access and the page don’t allow', () => {
        show()
        expect(offered()).toEqual(['new-chat-with', 'mark-read', 'switch-theme'])
        show({ agentId: 'pele' })
        expect(offered()).toEqual(['new-chat-with', 'toggle-sidebar', 'mark-read', 'switch-theme', 'new-chat', 'new-schedule', 'new-trigger'])
        show({ agentId: 'pele', mobile: true })
        expect(offered()).not.toContain('toggle-sidebar')
    })

    it('is gone with the screen that offered it', () => {
        show({ agentId: 'pele' })
        act(() => root.render(null))
        expect(offered()).toEqual([])
    })
})

describe('the shortcuts', () => {
    it('run what is offered, with the keys as they are now', () => {
        show({ agentId: 'pele' })
        expect(press('b', { ctrlKey: true }).defaultPrevented).toBe(true)
        expect(useNav.getState().sidebarCollapsed).toBe(true)
        act(() => useShortcuts.getState().setKeys('new-trigger', 'mod+j'))
        press('j', { ctrlKey: true })
        expect(address).toBe('/pele/triggers/new/edit')
    })

    it('open the search and shut it', () => {
        show()
        press('k', { ctrlKey: true })
        expect(useOmnisearch.getState().open).toBe(true)
        press('k', { ctrlKey: true })
        expect(useOmnisearch.getState().open).toBe(false)
    })

    it('leave the browser its keys where there is nothing to do', () => {
        show()
        expect(press('s', { ctrlKey: true }).defaultPrevented).toBe(false)
        expect(press('b', { ctrlKey: true }).defaultPrevented).toBe(false)
    })

    it('save once while the keys are held, from a text field too', () => {
        show({ saves: true })
        const field = host.querySelector('textarea')!
        press('s', { ctrlKey: true }, field)
        expect(press('s', { ctrlKey: true, repeat: true }, field).defaultPrevented).toBe(true)
        expect(save).toHaveBeenCalledTimes(1)
    })

    it('stop the reply with Escape, also from the message box, once nothing is open', () => {
        show({ saves: true })
        const menu = document.body.appendChild(document.createElement('div'))
        menu.setAttribute('role', 'menu')
        const shut = () => menu.remove()
        document.addEventListener('keydown', shut, { once: true })
        press('Escape')
        expect(stop).not.toHaveBeenCalled()
        press('Escape', {}, host.querySelector('textarea')!)
        expect(stop).toHaveBeenCalledTimes(1)
        const box = host.appendChild(document.createElement('div'))
        box.setAttribute('contenteditable', 'true')
        box.dataset.messageField = ''
        press('Escape', {}, box)
        expect(stop).toHaveBeenCalledTimes(2)
        // A search field clears itself with it.
        press('Escape', {}, host.appendChild(document.createElement('input')))
        expect(stop).toHaveBeenCalledTimes(2)
    })

    it('stay out of the way of an editor that used the keys', () => {
        show({ agentId: 'pele' })
        const field = host.querySelector('textarea')!
        field.addEventListener('keydown', (e) => e.preventDefault())
        press('b', { ctrlKey: true }, field)
        expect(useNav.getState().sidebarCollapsed).toBe(false)
    })
})
