// @vitest-environment happy-dom
import { MotionGlobalConfig } from 'motion/react'
import { act } from 'react'
import { createRoot, type Root } from 'react-dom/client'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'

vi.mock('../../api/client', async (original) => ({ ...(await original<object>()), api: { get: () => Promise.resolve([]) } }))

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

    it('is Stop while the agent works and nothing is typed', async () => {
        await draw({ busy: true })
        expect(button('Stop')).not.toBeNull()
        expect(host.querySelector('textarea')!.placeholder).toBe('Add to this reply')
    })
})
