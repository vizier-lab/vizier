// @vitest-environment happy-dom
import { MotionGlobalConfig } from 'motion/react'
import { act } from 'react'
import { createRoot, type Root } from 'react-dom/client'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'

vi.mock('../../api/client', async (original) => ({ ...(await original<object>()), api: { get: () => Promise.resolve([]) } }))

const uploadFile = vi.hoisted(() => vi.fn())
vi.mock('../../lib/upload', async (original) => ({ ...(await original<object>()), uploadFile }))

import { aborted, ApiError, type UploadInit } from '../../api/transport'
import { useCapabilities } from '../../stores/capabilities'
import { Composer } from './Composer'

// Unmounting mid-animation cancels it, which happy-dom reports as an unhandled rejection.
MotionGlobalConfig.skipAnimations = true

let host: HTMLElement
let root: Root
beforeEach(() => {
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

    it('is Stop while the agent works and nothing is typed', async () => {
        await draw({ busy: true })
        expect(button('Stop')).not.toBeNull()
        expect(host.querySelector('textarea')!.placeholder).toBe('Add to this reply')
    })
})

describe('sending a message with files', () => {
    /** An upload the test moves along by hand. */
    type Upload = { name: string; init: UploadInit; arrive: () => Promise<void>; fail: (e: Error) => Promise<void> }
    let uploads: Upload[]
    const latest = (name: string) => uploads.filter((u) => u.name === name).at(-1)!
    const stored = (name: string) => ({ filename: name, content: { local: `/api/v1/files/${name}` } })

    beforeEach(() => {
        uploads = []
        useCapabilities.setState({ maxUploadBytes: 100 })
        uploadFile.mockReset()
        uploadFile.mockImplementation((file: File, init: UploadInit) => new Promise((resolve, reject) => {
            init.signal?.addEventListener('abort', () => reject(aborted()))
            uploads.push({
                name: file.name,
                init,
                arrive: () => act(async () => resolve(stored(file.name))),
                fail: (e) => act(async () => reject(e)),
            })
        }))
    })

    const type = (text: string) =>
        act(async () => {
            const field = host.querySelector('textarea')!
            Object.getOwnPropertyDescriptor(HTMLTextAreaElement.prototype, 'value')!.set!.call(field, text)
            field.dispatchEvent(new Event('input', { bubbles: true }))
        })
    const enter = () =>
        act(async () => {
            host.querySelector('textarea')!.dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', bubbles: true, cancelable: true }))
        })
    const attach = (...names: string[]) =>
        act(async () => {
            const e = new Event('paste', { bubbles: true })
            Object.assign(e, { clipboardData: { files: names.map((name) => new File(['x'.repeat(name === 'big.mov' ? 101 : 10)], name)) } })
            host.querySelector('textarea')!.dispatchEvent(e)
        })
    const tiles = () => [...host.querySelectorAll<HTMLElement>('[data-state]')].map((t) => `${t.querySelector('[title]')!.textContent} ${t.dataset.state}`)
    const text = () => host.querySelector('textarea')!.value
    const HELD = 'Message not sent'
    const sentWith = (onSend: ReturnType<typeof vi.fn>) => onSend.mock.calls.map(([said, files]) => [said, files.map((f: { filename: string }) => f.filename)])

    it('sends once every file is stored, and shows how far each has got', async () => {
        const onSend = vi.fn()
        await draw({ onSend })
        await type('from the visit')
        await attach('a.txt', 'b.txt')
        expect(uploadFile).not.toHaveBeenCalled()
        await press(button('Send'))
        expect(host.textContent).toContain('Sending 2 files · 0 of 20 B')
        await act(async () => latest('a.txt').init.onProgress!({ sent: 4, total: 12 }))
        expect(host.textContent).toContain('4 of 10 B')
        expect(host.textContent).toContain('4 of 20 B')
        // All gone, but not yet stored.
        await act(async () => latest('a.txt').init.onProgress!({ sent: 12, total: 12 }))
        expect(tiles()).toEqual(['a.txt saving', 'b.txt sending'])
        await latest('a.txt').arrive()
        expect(host.textContent).toContain('Sending 1 file ·')
        expect(onSend).not.toHaveBeenCalled()
        await latest('b.txt').arrive()
        expect(sentWith(onSend)).toEqual([['from the visit', ['a.txt', 'b.txt']]])
        expect([tiles(), text()]).toEqual([[], ''])
    })

    it('holds the message when a file fails, and sends only that one again', async () => {
        const onSend = vi.fn()
        await draw({ onSend })
        await type('from the visit')
        await attach('a.txt', 'b.txt')
        await press(button('Send'))
        await latest('b.txt').fail(new ApiError(0, 'unreachable', 'The connection to the server was lost.'))
        await latest('a.txt').arrive()
        expect(onSend).not.toHaveBeenCalled()
        expect([tiles(), text()]).toEqual([['a.txt sent', 'b.txt failed'], 'from the visit'])
        expect(host.querySelector('[role=alert]')!.textContent).toContain(HELD)
        expect(host.textContent).toContain('Connection dropped')

        await press(button('Send'))
        expect(host.textContent).not.toContain(HELD)
        expect(uploads.map((u) => u.name)).toEqual(['a.txt', 'b.txt', 'b.txt'])
        await latest('b.txt').arrive()
        expect(sentWith(onSend)).toEqual([['from the visit', ['a.txt', 'b.txt']]])
    })

    it('lets the message go without a failed file that is taken out', async () => {
        const onSend = vi.fn()
        await draw({ onSend })
        await attach('a.txt', 'b.txt')
        await press(button('Send'))
        await latest('b.txt').fail(new Error('no space left'))
        await latest('a.txt').arrive()
        await press(button('Remove b.txt'))
        expect(host.textContent).not.toContain(HELD)
        expect(onSend).not.toHaveBeenCalled()
        await press(button('Send'))
        expect(sentWith(onSend)).toEqual([['', ['a.txt']]])
        expect(uploads).toHaveLength(2)
    })

    it('calls one file off and sends the others', async () => {
        const onSend = vi.fn()
        await draw({ onSend })
        await attach('a.txt', 'b.txt')
        await press(button('Send'))
        await press(button('Cancel a.txt'))
        expect(latest('a.txt').init.signal!.aborted).toBe(true)
        expect(tiles()).toEqual(['b.txt sending'])
        await latest('b.txt').arrive()
        expect(sentWith(onSend)).toEqual([['', ['b.txt']]])
    })

    it('calls the whole send off and puts everything back', async () => {
        const onSend = vi.fn()
        await draw({ onSend })
        await type('from the visit')
        await attach('a.txt', 'b.txt', 'c.txt')
        await press(button('Send'))
        await latest('a.txt').arrive()
        await press([...host.querySelectorAll('button')].find((b) => b.textContent === 'Cancel')!)
        expect([tiles(), text()]).toEqual([['a.txt sent', 'b.txt ready', 'c.txt ready'], 'from the visit'])
        expect(host.textContent).not.toContain(HELD)
        expect(onSend).not.toHaveBeenCalled()

        await press(button('Send'))
        await latest('b.txt').arrive()
        await latest('c.txt').arrive()
        expect(uploads.map((u) => u.name)).toEqual(['a.txt', 'b.txt', 'c.txt', 'b.txt', 'c.txt'])
        expect(sentWith(onSend)).toEqual([['from the visit', ['a.txt', 'b.txt', 'c.txt']]])
    })

    it('never sends a file over the limit, nor waits for it', async () => {
        const onSend = vi.fn()
        await draw({ onSend })
        await attach('big.mov')
        expect(host.textContent).toMatch(/Over the \d+ MB limit/)
        expect(button('Send')!.disabled).toBe(true)
        await type('look')
        await attach('a.txt')
        await press(button('Send'))
        await latest('a.txt').arrive()
        expect(sentWith(onSend)).toEqual([['look', ['a.txt']]])
        expect(tiles()).toEqual(['big.mov failed'])
        expect(host.textContent).not.toContain(HELD)
    })

    it('takes a file of any size where there is no limit', async () => {
        useCapabilities.setState({ maxUploadBytes: null })
        await draw()
        await attach('big.mov')
        expect(tiles()).toEqual(['big.mov ready'])
    })

    it('sends once, however often Send is asked for', async () => {
        const onSend = vi.fn()
        await draw({ onSend })
        await type('once')
        await attach('a.txt')
        await press(button('Send'))
        await enter()
        await press(button('Uploading'))
        expect(uploads).toHaveLength(1)
        await latest('a.txt').arrive()
        expect(onSend).toHaveBeenCalledOnce()
    })

    it('sends to the conversation it was written in, though another is open by then', async () => {
        const first = vi.fn()
        const second = vi.fn()
        await draw({ onSend: first })
        await type('for the first')
        await attach('a.txt')
        await press(button('Send'))
        await draw({ onSend: second })
        await latest('a.txt').arrive()
        expect(sentWith(first)).toEqual([['for the first', ['a.txt']]])
        expect(second).not.toHaveBeenCalled()
    })

    it('keeps what is typed while the files are on their way', async () => {
        const onSend = vi.fn()
        await draw({ onSend })
        await type('first')
        await attach('a.txt')
        await press(button('Send'))
        await type('second')
        await latest('a.txt').arrive()
        expect(sentWith(onSend)).toEqual([['first', ['a.txt']]])
        expect(text()).toBe('second')
    })
})
