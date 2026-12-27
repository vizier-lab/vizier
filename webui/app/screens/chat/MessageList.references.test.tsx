// @vitest-environment happy-dom
import { act } from 'react'
import { createRoot, type Root } from 'react-dom/client'
import { MemoryRouter } from 'react-router'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import type { ChatMessage, SessionFileRecord } from '../../api/frames'
import { emptyTopic } from '../../lib/frames'
import { ReferringContext } from '../shared/references'
import { MessageList } from './MessageList'

vi.mock('../../api/transport', () => ({ isDesktop: false, transport: { authMode: 'http' } }))
vi.mock('../../stores/linkTargets', () => ({ useLinkTargets: (pick: (s: unknown) => unknown) => pick({ loaded: {}, refresh: () => Promise.resolve(), resolve: () => Promise.resolve({}) }) }))

const session = { agent_id: 'oz', channel: 'vizier-webui', topic: 't' }
const at = '2026-10-23T10:00:00Z'
const asked = (uid: string, chat: string, metadata?: unknown): ChatMessage =>
    ({ uid, timestamp: at, vizier_session: session, content: { Request: { timestamp: at, user: 'me', content: { chat }, metadata } } }) as ChatMessage
const answered = (uid: string, content: string): ChatMessage =>
    ({ uid, timestamp: at, vizier_session: session, content: { Response: { timestamp: at, content: { message: { content } } } } }) as unknown as ChatMessage

let host: HTMLDivElement
let root: Root
beforeEach(() => {
    Object.defineProperty(Element.prototype, 'animate', { value: undefined, configurable: true })
    ;(globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true
    host = document.body.appendChild(document.createElement('div'))
    root = createRoot(host)
})
afterEach(() => {
    act(() => root.unmount())
    host.remove()
})

const refer = vi.fn()
const draw = (entries: ChatMessage[], writable = true, files: SessionFileRecord[] = []) =>
    act(() =>
        root.render(
            <MemoryRouter>
                <ReferringContext.Provider value={writable ? { files, refer } : null}>
                    <MessageList
                        state={{ ...emptyTopic(session), entries, files }}
                        agent={{ id: 'oz', name: 'Oz' }}
                        hasOlder={false}
                        loadingOlder={false}
                        onLoadOlder={() => {}}
                        onReact={() => {}}
                    />
                </ReferringContext.Provider>
            </MemoryRouter>
        )
    )
const reply = () => host.querySelector<HTMLButtonElement>('button[aria-label^="Reply"]')

describe('replying to a message', () => {
    it('quotes it as it reads, and names it', () => {
        draw([asked('q', 'plan?'), answered('r1', '## Plan\n\nAdd **columns** first.')])
        act(() => reply()!.click())
        expect(refer).toHaveBeenCalledWith({ kind: 'quote', text: 'Plan Add columns first.', uid: 'r1' })
    })

    it('is not offered where nothing can be written', () => {
        draw([asked('q', 'plan?'), answered('r1', 'Add columns.')], false)
        expect(reply()).toBeNull()
    })

    it('leads from the quote on a sent message back to what it quotes', () => {
        draw([asked('q', 'plan?'), answered('r1', 'Add columns.'), asked('q2', 'why?', { replying_to: [{ quote: 'columns', message: 'r1' }, { file: 'gone.csv' }] })])
        const sent = host.querySelector('[data-history-uid="q2"]')!
        expect(sent.textContent).toContain('gone.csv')
        act(() => [...sent.querySelectorAll('button')].find((b) => b.textContent?.includes('columns'))!.click())
        expect([...host.querySelectorAll('[data-found]')].map((n) => n.getAttribute('data-history-uid'))).toEqual(['r1'])
    })
})

describe('what a message carries', () => {
    const sent = (chat: string): ChatMessage => {
        const m = asked('m', chat)
        m.content.Request!.attachments = [{ filename: 'plan.pdf', content: { url: 'https://cdn.example/plan.pdf' } }]
        return m
    }

    it('sits under the bubble, not in it', () => {
        draw([sent('read this')])
        expect(host.querySelector('[data-bubble]')!.textContent).toBe('read this')
        expect(host.querySelector('[data-attachments]')!.textContent).toContain('plan.pdf')
    })

    it('has no empty bubble over it when nothing was said', () => {
        draw([sent('')])
        expect(host.querySelector('[data-bubble]')).toBeNull()
        expect(host.querySelector('[data-attachments]')!.textContent).toContain('plan.pdf')
    })
})
