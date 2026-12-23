// @vitest-environment happy-dom
import { act } from 'react'
import { createRoot, type Root } from 'react-dom/client'
import { MemoryRouter, useLocation } from 'react-router'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import type { SearchResponse } from '../../api/endpoints/search'
import { useAgents } from '../../stores/agents'
import { useOmnisearch } from '../../stores/omnisearch'
import { useAppActions } from '../../layouts/useAppActions'
import { Omnisearch } from './Omnisearch'

const search = vi.hoisted(() => vi.fn())
vi.mock('../../api/endpoints/search', () => ({ search }))
vi.mock('../../api/transport', () => ({ isDesktop: false, transport: { authMode: 'http' } }))

const nothing: SearchResponse = { groups: [], indexing: false }
const invoices: SearchResponse = {
    indexing: false,
    groups: [
        {
            kind: 'messages',
            total: 5,
            results: [
                {
                    kind: 'messages',
                    id: 'u1',
                    title: 'Supplier talk',
                    agent: { id: 'pele', name: 'Pele' },
                    excerpt: 'two invoices from Hartmann',
                    matches: [[4, 12]],
                    at: '2026-12-01T09:00:00Z',
                    facts: { author: 'agent' },
                    target: { route: 'chat', params: { agent: 'pele', channel: 'http__ana__vizier-webui', topic: 'q4', at: 'u1' } },
                },
            ],
        },
    ],
}

let host: HTMLDivElement
let root: Root
let address = ''

function Address() {
    const at = useLocation()
    address = at.pathname + at.search
    return null
}

/** The shell's part: what can be run from here. */
function Actions() {
    useAppActions({ agentId: 'pele', view: 'agent', mobile: false })
    return null
}

const text = () => host.textContent ?? ''
const field = () => host.querySelector('input[type="text"], input:not([type])') as HTMLInputElement
const wait = (ms = 200) => act(() => new Promise<void>((done) => setTimeout(done, ms)))

async function type(value: string) {
    act(() => {
        const set = Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value')!.set!
        set.call(field(), value)
        field().dispatchEvent(new Event('input', { bubbles: true }))
    })
    await wait()
}

const press = (key: string) =>
    act(() => {
        field().dispatchEvent(new KeyboardEvent('keydown', { key, bubbles: true, cancelable: true }))
    })

beforeEach(async () => {
    ;(globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true
    Object.defineProperty(Element.prototype, 'animate', { value: undefined, configurable: true })
    search.mockReset()
    useAgents.setState({ agents: [{ agent_id: 'pele', name: 'Pele', access: { level: 'owner', actions: ['chat'] } }], health: {} })
    host = document.body.appendChild(document.createElement('div'))
    root = createRoot(host)
    act(() => {
        useOmnisearch.getState().setOpen(true)
        root.render(
            <MemoryRouter initialEntries={['/pele/chat/now']}>
                <Actions />
                <Omnisearch agentId="pele" />
                <Address />
            </MemoryRouter>
        )
    })
    await wait(20)
})
afterEach(() => {
    act(() => {
        useOmnisearch.getState().setOpen(false)
        root.unmount()
    })
    host.remove()
})

describe('the search box', () => {
    it('opens on the agents, narrowed to the one it was opened in', () => {
        expect(text()).toContain('Agents')
        expect(text()).toContain('here')
        expect(field().placeholder).toBe('Search in Pele')
        press('Backspace')
        expect(field().placeholder).toBe('Search every agent')
    })

    it('shows what the server found and opens a message at its line', async () => {
        search.mockResolvedValue(invoices)
        await type('invoices')
        expect(search).toHaveBeenCalledWith('invoices', { agent: 'pele', kinds: [] }, expect.anything())
        expect(text()).toContain('two invoices from Hartmann')
        expect(text()).toContain('Show all 5')
        press('Enter')
        await wait(20)
        expect(address).toBe('/pele/chat/q4?at=u1')
        expect(useOmnisearch.getState().open).toBe(false)
    })

    it('says what it found nothing of, and offers every agent', async () => {
        search.mockResolvedValue(nothing)
        await type('zebra')
        expect(text()).toContain('Nothing in Pele for “zebra”')
        expect(text()).toContain('search every agent')
    })

    it('says what could not be searched, and asks again', async () => {
        search.mockRejectedValue(new Error('down'))
        await type('zebra')
        expect(text()).toContain('Chats, memory and artifacts couldn’t be searched')
        expect(text()).not.toContain('Nothing in Pele')
        search.mockResolvedValue(invoices)
        act(() => [...host.querySelectorAll('button')].find((b) => b.textContent === 'Try again')!.click())
        await wait()
        expect(text()).toContain('two invoices from Hartmann')
    })

    it('lists commands after >', async () => {
        await type('>new chat')
        expect(text()).toContain('New chat with Pele')
        expect(search).not.toHaveBeenCalled()
        press('Enter')
        await wait(20)
        expect(address).toMatch(/^\/pele\/chat\/[\w-]{10}$/)
    })
    it('shows a command’s keys, and asks which agent where it needs one', async () => {
        await type('>new chat')
        expect(text()).toContain('Ctrl Shift O')
        press('ArrowDown')
        press('Enter')
        await wait(20)
        expect(useOmnisearch.getState()).toMatchObject({ open: true, picking: 'chat' })
        expect(field().placeholder).toBe('Choose an agent')
        expect(field().value).toBe('')
        press('Backspace')
        expect(field().placeholder).toBe('Search in Pele')
    })
})
