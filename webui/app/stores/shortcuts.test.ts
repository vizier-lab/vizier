import { beforeEach, describe, expect, it, vi } from 'vitest'

const shell = vi.hoisted(() => ({ get: vi.fn(), set: vi.fn() }))
vi.mock('../api/transport', () => ({ transport: { desktop: { shortcut: shell } }, transportReady: Promise.resolve() }))

const held = new Map<string, string>()
vi.stubGlobal('localStorage', {
    getItem: (k: string) => held.get(k) ?? null,
    setItem: (k: string, v: string) => held.set(k, v),
    removeItem: (k: string) => held.delete(k),
})
const { actionFor, holderOf, keysOf, useShortcuts } = await import('./shortcuts')
const now = () => useShortcuts.getState()
const settle = () => new Promise((done) => setTimeout(done, 0))

beforeEach(() => {
    held.clear()
    shell.get.mockReset()
    shell.set.mockReset().mockImplementation(async (keys: string | null) => ({ keys, problem: null }))
    useShortcuts.setState({ changed: {}, problem: null })
})

describe('the shortcuts', () => {
    it('are the ones they start with until changed, and are kept on this device', () => {
        expect(actionFor('mod+k', now().changed)).toBe('search')
        now().setKeys('search', 'mod+p')
        expect(actionFor('mod+p', now().changed)).toBe('search')
        expect(actionFor('mod+k', now().changed)).toBeUndefined()
        expect(JSON.parse(held.get('vizier.shortcuts')!)).toEqual({ search: 'mod+p' })
    })

    it('are taken from whichever action had them', () => {
        now().setKeys('switch-theme', 'mod+b')
        expect(actionFor('mod+b', now().changed)).toBe('switch-theme')
        expect(keysOf('toggle-sidebar', now().changed)).toBeUndefined()
        now().setKeys('stop', 'mod+b')
        // One that starts without keys is simply back where it started.
        expect(now().changed).toEqual({ 'toggle-sidebar': null, stop: 'mod+b' })
    })

    it('count as unchanged once they are the first ones again', () => {
        now().setKeys('search', null)
        now().setKeys('search', 'mod+k')
        expect(now().changed).toEqual({})
    })

    it('say what holds the keys', () => {
        expect(holderOf('mod+enter', 'stop', {}, false)).toEqual({ title: 'Send after this reply', fixed: true })
        expect(holderOf('mod+b', 'stop', {}, false)).toEqual({ title: 'Hide or show the sidebar', fixed: false })
        expect(holderOf('mod+b', 'toggle-sidebar', {}, false)).toBeUndefined()
    })
})

describe('the global shortcut', () => {
    it('is held by the shell, not by this device’s page', async () => {
        shell.set.mockResolvedValue({ keys: 'mod+shift+space', problem: 'taken' })
        now().setKeys('open-companion', 'mod+shift+space')
        await settle()
        expect(shell.set).toHaveBeenCalledWith('mod+shift+space')
        expect(now().problem).toBe('taken')
        expect(JSON.parse(held.get('vizier.shortcuts')!)).toEqual({})
    })

    it('is given up when another action takes its keys, and by a reset', async () => {
        shell.get.mockResolvedValue({ keys: 'mod+j', problem: null })
        await now().load()
        expect(keysOf('open-companion', now().changed)).toBe('mod+j')
        now().setKeys('new-chat', 'mod+j')
        await settle()
        expect(shell.set).toHaveBeenLastCalledWith(null)

        now().setKeys('open-companion', 'mod+u')
        await settle()
        now().resetAll()
        await settle()
        expect(shell.set).toHaveBeenLastCalledWith(null)
        expect(now().changed).toEqual({})
    })
})
