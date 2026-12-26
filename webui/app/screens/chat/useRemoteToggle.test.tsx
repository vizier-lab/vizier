// @vitest-environment happy-dom
import { Composer as LibraryComposer } from '@vizier/design'
import { MotionGlobalConfig } from 'motion/react'
import { act } from 'react'
import { createRoot, type Root } from 'react-dom/client'
import { MemoryRouter } from 'react-router'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'

const shell = vi.hoisted(() => ({ web: { enabled: true, allow_network: true, port: 1 }, authMode: 'desktop' }))
vi.mock('../../api/transport', async (original) => ({
    ...(await original<object>()),
    isDesktop: true,
    transport: {
        get authMode() {
            return shell.authMode
        },
        desktop: { settingsGet: async () => ({ web_access: shell.web }) },
    },
}))

import { registerClientTool } from '../../lib/clientTools'
import { useAgentAccess } from '../../stores/agentAccess'
import { useRemote, type TurnOnResult } from '../../stores/remote'
import { useRemoteToggle } from './useRemoteToggle'

MotionGlobalConfig.skipAnimations = true

const on = new Set<string>()
for (const [name, label, remote] of [['open', 'Web browser', true], ['click', 'Companion', false]] as const)
    registerClientTool({
        definition: { name, category: name, description: name, input_schema: { type: 'object' } } as never,
        handle: () => null,
        offered: () => on.has(name),
        device: { label, remote },
    })
const connect = (...names: string[]) => {
    on.clear()
    names.forEach((name) => on.add(name))
    useAgentAccess.setState({ browser: on.has('open'), companion: on.has('click') })
}

const turnOn = vi.fn(async (_agent: string, _topic: string, _replace?: boolean): Promise<TurnOnResult> => ({ ok: true }))
const turnOff = vi.fn(async () => {})

function Box() {
    return <LibraryComposer agentName="Oz" value="" onValueChange={() => {}} onSend={() => {}} remote={useRemoteToggle('oz', 't')} />
}

let host: HTMLElement
let root: Root
beforeEach(() => {
    ;(globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true
    host = document.body.appendChild(document.createElement('div'))
    root = createRoot(host)
    shell.web = { enabled: true, allow_network: true, port: 1 }
    shell.authMode = 'desktop'
    connect('open', 'click')
    turnOn.mockReset().mockResolvedValue({ ok: true })
    turnOff.mockClear()
    useRemote.setState({ hosted: {}, seen: {}, sleepReason: null, turnOn, turnOff })
})
afterEach(() => {
    act(() => root.unmount())
    host.remove()
})

const draw = () => act(async () => root.render(<MemoryRouter><Box /></MemoryRouter>))
const button = (label: string) =>
    [...document.querySelectorAll('button')].find((b) => b.getAttribute('aria-label') === label || b.textContent === label)
const press = (label: string) => act(async () => button(label)!.click())
const panel = () => document.querySelector('[role=dialog]')?.textContent

describe('the remote mode button', () => {
    it('is there only for an agent with a tool other devices can use', async () => {
        connect('click')
        await draw()
        expect(button('Remote mode')).toBeUndefined()
        await act(async () => connect('open'))
        expect(button('Remote mode')).toBeDefined()
    })

    it('opens a panel that says what is lent and what stays, and turns on only when told', async () => {
        await draw()
        await press('Remote mode')
        expect(panel()).toContain('Web browserAvailable')
        expect(panel()).toContain('CompanionOnly at this computer')
        expect(panel()).not.toContain('web access')
        expect(turnOn).not.toHaveBeenCalled()
        await press('Turn on')
        expect(turnOn).toHaveBeenCalledWith('oz', 't', false)
    })

    it('closes on Escape and on its ×, and stays on', async () => {
        useRemote.setState({ hosted: { 'oz/t': { state: 'on', name: 'Mac', lends: ['Web browser'] } } })
        await draw()
        await press('Remote mode is on')
        await act(async () => void document.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape' })))
        expect(panel()).toBeUndefined()
        await press('Remote mode is on')
        await press('Close')
        expect(panel()).toBeUndefined()
        expect(turnOff).not.toHaveBeenCalled()
        await press('Remote mode is on')
        await press('Turn off')
        expect(turnOff).toHaveBeenCalledWith('oz', 't')
    })

    it('asks before it takes the chat from another computer', async () => {
        useRemote.setState({ seen: { 'oz/t': { host_id: 'mini', name: 'Mac mini', lends: ['Web browser'], connected: true } } })
        turnOn.mockResolvedValueOnce({ ok: false, reason: 'taken' })
        await draw()
        await press('Remote mode')
        await press('Turn on')
        expect(panel()).toContain('Remote mode is on for this chat on Mac mini. Using this computer turns it off there.')
        await press('Use this computer')
        expect(turnOn).toHaveBeenLastCalledWith('oz', 't', true)
    })

    it('says why it did not turn on', async () => {
        turnOn.mockResolvedValueOnce({ ok: false, reason: 'offline' })
        await draw()
        await press('Remote mode')
        await press('Turn on')
        expect(panel()).toContain('the server didn’t answer')
        expect(button('Turn on')).toBeDefined()
    })

    it('says that other devices can’t reach this computer’s own workspace, and only that one', async () => {
        shell.web = { enabled: false, allow_network: false, port: 1 }
        await draw()
        await press('Remote mode')
        expect(panel()).toContain('web access is off.')
        await press('Close')
        shell.web = { enabled: true, allow_network: false, port: 1 }
        await press('Remote mode')
        expect(panel()).toContain('open to this computer only')
        await press('Close')
        shell.authMode = 'desktop-remote'
        await press('Remote mode')
        expect(panel()).not.toContain('web access')
    })

    it('says when the system would not stay awake', async () => {
        useRemote.setState({ hosted: { 'oz/t': { state: 'on', name: 'Mac', lends: ['Web browser'] } }, sleepReason: 'refused' })
        await draw()
        await press('Remote mode is on')
        expect(panel()).toContain('This computer may go to sleep')
    })
})
