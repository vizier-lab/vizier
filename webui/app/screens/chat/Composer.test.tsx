// @vitest-environment happy-dom
import { MotionGlobalConfig } from 'motion/react'
import { act } from 'react'
import { createRoot, type Root } from 'react-dom/client'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'

vi.mock('../../api/client', async (original) => ({ ...(await original<object>()), api: { get: () => Promise.resolve([]) } }))

vi.mock('../../lib/upload', async (original) => ({ ...(await original<object>()), uploadFile: vi.fn() }))

import { uploadFile } from '../../lib/upload'
import { draftKey, useDrafts } from '../../stores/chatDrafts'
import { offerOf } from '../../stores/actions'
import { Composer } from './Composer'

// Unmounting mid-animation cancels it, which happy-dom reports as an unhandled rejection.
MotionGlobalConfig.skipAnimations = true

const stored = new Map<string, string>()
let host: HTMLElement
let root: Root
beforeEach(() => {
    stored.clear()
    ;(globalThis as { localStorage?: unknown }).localStorage = {
        getItem: (k: string) => stored.get(k) ?? null,
        setItem: (k: string, v: string) => void stored.set(k, v),
        removeItem: (k: string) => void stored.delete(k),
    }
    ;(globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true
    host = document.body.appendChild(document.createElement('div'))
    root = createRoot(host)
})
afterEach(() => {
    act(() => root.unmount())
    host.remove()
})

const draw = async (props: Partial<Parameters<typeof Composer>[0]> = {}) =>
    act(async () => {
        root.render(
            <Composer
                agentId="oz"
                agentName="Archivist"
                sttEnabled
                ttsEnabled
                busy={false}
                onSend={() => {}}
                onSendAudio={() => {}}
                onCommand={() => {}}
                onStop={() => {}}
                {...props}
            />
        )
    })
const button = (label: string) => document.querySelector<HTMLButtonElement>(`button[aria-label^="${label}"]`)
const press = (el: HTMLElement | null) => act(async () => el!.click())
const menu = () => [...document.querySelectorAll('[role^=menuitem]')].map((i) => i.textContent)

describe('the message box', () => {
    it('keeps what can be added behind the plus, and no skills there', async () => {
        await draw()
        expect(button('Attach files')).toBeNull()
        await press(button('Add to the message'))
        expect(menu()).toEqual(['Attach files', 'Record a voice message', 'Ask for a spoken reply'])
    })

    it('offers only what the agent can do', async () => {
        await draw({ sttEnabled: false, ttsEnabled: false })
        await press(button('Add to the message'))
        expect(menu()).toEqual(['Attach files'])
    })

    it('shows a spoken reply while it is asked for, and takes it back there', async () => {
        await draw()
        await press(button('Add to the message'))
        await press(document.querySelector<HTMLElement>('[role=menuitemcheckbox]'))
        await press(button('Spoken reply is on'))
        expect(button('Spoken reply is on')).toBeNull()
    })

    it('says what is running, and nothing when nothing is', async () => {
        await draw()
        expect(host.textContent).not.toContain('running')
        const onToggle = vi.fn()
        await draw({ work: { count: 3, word: 'running', live: true, open: false, onToggle } })
        await press(button('3 running'))
        expect(onToggle).toHaveBeenCalledOnce()
    })

    it('keeps the companion button with the tools before Send, and says when it is on', async () => {
        const onToggle = vi.fn()
        await draw({ companion: { on: false, onToggle }, beforeSend: <button aria-label="Model" /> })
        const labels = [...document.querySelectorAll('button')].map((b) => b.getAttribute('aria-label'))
        expect(labels).toEqual(['Add to the message', 'Companion mode', 'Model', 'Send'])
        await press(button('Companion mode'))
        expect(onToggle).toHaveBeenCalledOnce()
        await draw({ companion: { on: true, onToggle } })
        expect(button('End companion mode')!.className).toContain('text-(--composer-edge)')
    })

    it('runs the light only while the agent works', async () => {
        const light = () => host.querySelector('[data-composer-box] rect.animate-comet-run')
        await draw()
        expect(light()).toBeNull()
        await draw({ busy: true })
        expect(light()).not.toBeNull()
    })

    const drag = (type: string, el: Element, file?: File) =>
        act(async () => {
            const e = new Event(type, { bubbles: true, cancelable: true })
            Object.assign(e, { dataTransfer: { types: ['Files'], files: file ? [file] : [] } })
            el.dispatchEvent(e)
        })

    it('takes files dropped anywhere on its panel', async () => {
        host.setAttribute('data-inset', '')
        await draw()
        await drag('dragover', host)
        expect(host.textContent).toContain('Drop to attach')
        await drag('drop', host, new File(['x'], 'notes.md'))
        expect(host.textContent).not.toContain('Drop to attach')
        expect(host.textContent).toContain('notes.md')
    })

    it('leaves a picture dragged out of the page alone', async () => {
        host.setAttribute('data-inset', '')
        await draw()
        await drag('dragstart', host)
        await drag('dragover', host)
        expect(host.textContent).not.toContain('Drop to attach')
        await drag('dragend', host)
    })

    const type = (text: string) =>
        act(async () => {
            const field = host.querySelector('textarea')!
            Object.getOwnPropertyDescriptor(HTMLTextAreaElement.prototype, 'value')!.set!.call(field, text)
            field.dispatchEvent(new Event('input', { bubbles: true }))
        })
    const key = (name: string) =>
        act(async () => {
            host.querySelector('textarea')!.dispatchEvent(new KeyboardEvent('keydown', { key: name, bubbles: true, cancelable: true }))
        })
    const rows = () => [...host.querySelectorAll<HTMLElement>('[data-composer-box] [role=option]')]
    const highlighted = () => rows().findIndex((r) => r.getAttribute('aria-selected') === 'true')

    it('opens the slash menu inside its box, and the keys and the pointer share one highlight', async () => {
        await draw()
        await type('/')
        expect(rows().length).toBeGreaterThan(2)
        await key('ArrowDown')
        expect(highlighted()).toBe(1)
        await act(async () => rows()[2].dispatchEvent(new Event('pointermove', { bubbles: true })))
        expect(highlighted()).toBe(2)
        await press(rows()[0])
        expect(host.querySelector('textarea')!.value).toBe('/checkpoint ')
    })

    it('gives the menu the place of what is open, and Escape brings that back', async () => {
        const onClose = vi.fn()
        await draw({ opened: { content: <p id="aside">Three retries</p>, onClose, persistent: true } })
        const aside = host.querySelector('#aside')!
        await type('/')
        expect(aside.parentElement!.className).toBe('hidden')
        await key('Escape')
        expect(host.querySelector('#aside')).toBe(aside)
        expect(aside.parentElement!.className).toBe('contents')
        expect(onClose).not.toHaveBeenCalled()
    })

    const field = () => host.querySelector('textarea')!
    const [first, second] = ['a', 'b'].map((topic) => draftKey('u', 'oz', 'web', topic))
    const drop = (name: string) => drag('drop', host, new File(['x'], name))

    it('keeps what is typed and attached with its conversation', async () => {
        host.setAttribute('data-inset', '')
        await draw({ draft: first })
        await type('half a thought')
        await drop('notes.md')
        await draw({ draft: second })
        expect(field().value).toBe('')
        expect(host.textContent).not.toContain('notes.md')
        await draw({ draft: first })
        expect(field().value).toBe('half a thought')
        expect(host.textContent).toContain('notes.md')
        useDrafts.getState().forget(first)
    })

    it('reads the text back after a reload, and forgets it once sent', async () => {
        await draw({ draft: first })
        await type('half a thought')
        await act(async () => useDrafts.setState({ text: {}, files: {} }))
        expect(field().value).toBe('half a thought')
        await press(button('Send'))
        expect(field().value).toBe('')
        expect(stored.has(first)).toBe(false)
    })

    it('carries what it is about with the message, and keeps it over a reload', async () => {
        const onSend = vi.fn()
        await draw({ draft: first, onSend })
        const refer = (r: Parameters<ReturnType<typeof useDrafts.getState>['refer']>[1]) => act(async () => useDrafts.getState().refer(first, r))
        await refer({ kind: 'file', name: 'counts.csv' })
        await refer({ kind: 'file', name: 'counts.csv' })
        await refer({ kind: 'quote', text: 'the counts match', uid: 'r1' })
        await act(async () => useDrafts.setState({ text: {}, files: {}, references: {} }))
        expect(host.textContent!.split('counts.csv')).toHaveLength(2)
        // On their own they say nothing yet.
        expect(button('Send')!.disabled).toBe(true)
        await type('why?')
        await press(button('Send'))
        expect(onSend.mock.calls[0][4]).toEqual([
            { kind: 'file', name: 'counts.csv' },
            { kind: 'quote', text: 'the counts match', uid: 'r1' },
        ])
        expect(host.textContent).not.toContain('counts.csv')
        expect(stored.size).toBe(0)
    })

    it('keeps everything when the message could not go out', async () => {
        vi.mocked(uploadFile).mockResolvedValue({ filename: 'notes.md', content: { local: 'x' } } as never)
        host.setAttribute('data-inset', '')
        const onSend = vi.fn((): boolean => false)
        await draw({ draft: first, onSend })
        await type('see this')
        await drop('notes.md')
        await act(async () => useDrafts.getState().refer(first, { kind: 'quote', text: 'the counts match' }))
        await press(button('Send'))
        expect(field().value).toBe('see this')
        expect(host.textContent).toContain('notes.md')
        expect(host.textContent).toContain('the counts match')
        onSend.mockReturnValue(true)
        await press(button('Send'))
        expect(field().value).toBe('')
        expect(host.textContent).not.toContain('notes.md')
    })

    it('puts back a draft that made way for a command', async () => {
        await draw({ draft: first })
        await type('half a thought')
        await act(async () => offerOf('checkpoint')!.run())
        expect(field().value).toBe('/checkpoint')
        await draw({ draft: second })
        await draw({ draft: first })
        expect(field().value).toBe('half a thought')
        await act(async () => useDrafts.getState().forget(first))
    })

    it('settles the conversation an upload was sent from, not the one on screen', async () => {
        let done = (_: unknown) => {}
        vi.mocked(uploadFile).mockReturnValue(new Promise((resolve) => (done = resolve)) as never)
        host.setAttribute('data-inset', '')
        const sent = vi.fn()
        const other = vi.fn()
        await draw({ draft: first, onSend: sent })
        await type('see this')
        await drop('notes.md')
        await press(button('Send'))
        await draw({ draft: second, onSend: other })
        expect(button('Uploading')).toBeNull()
        await type('something else')
        await act(async () => done({ filename: 'notes.md', content: { local: 'x' } }))
        expect(sent).toHaveBeenCalledOnce()
        expect(other).not.toHaveBeenCalled()
        expect(field().value).toBe('something else')
        await draw({ draft: first })
        expect(field().value).toBe('')
        expect(host.textContent).not.toContain('notes.md')
        await act(async () => useDrafts.getState().forget(second))
    })

    it('is Stop while the agent works and nothing is typed', async () => {
        await draw({ busy: true })
        expect(button('Stop')).not.toBeNull()
        expect(host.querySelector('textarea')!.placeholder).toBe('Add to this reply')
    })
})
