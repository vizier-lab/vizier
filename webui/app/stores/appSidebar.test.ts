import { beforeEach, describe, expect, it, vi } from 'vitest'
import { sidebarKey, sidebarOf, sidebarOpen, useAppSidebar } from './appSidebar'

const kept = new Map<string, string>()
vi.stubGlobal('localStorage', {
    getItem: (k: string) => kept.get(k) ?? null,
    setItem: (k: string, v: string) => void kept.set(k, v),
    removeItem: (k: string) => void kept.delete(k),
})

const entries = () => useAppSidebar.getState().entries
const nav = { rows: [{ id: 'a', label: 'A' }] }

describe('app sidebars', () => {
    beforeEach(() => {
        kept.clear()
        useAppSidebar.setState({ entries: {}, open: {} })
    })

    it('is live once the page said, and kept for the next run', () => {
        const detach = useAppSidebar.getState().attach('ap_1', vi.fn())
        expect(entries().ap_1.live).toBe(false)
        useAppSidebar.getState().set('ap_1', nav)
        expect([entries().ap_1.live, sidebarOf(entries(), 'ap_1')]).toEqual([true, nav])
        detach()
        expect([entries().ap_1.live, sidebarOf(entries(), 'ap_1')]).toEqual([false, nav])
        expect(JSON.parse(localStorage.getItem('vizier.app.sidebar.ap_1')!)).toEqual(nav)
    })

    it('keeps what it had when the next cannot be read, and null takes it away', () => {
        useAppSidebar.getState().set('ap_2', nav)
        expect(useAppSidebar.getState().set('ap_2', 'no')).toHaveLength(1)
        expect(sidebarOf(entries(), 'ap_2')).toEqual(nav)
        useAppSidebar.getState().set('ap_2', null)
        expect(sidebarOf(entries(), 'ap_2')).toBeNull()
        expect(localStorage.getItem('vizier.app.sidebar.ap_2')).toBeNull()
    })

    it('keeps nothing of a test run', () => {
        const key = sidebarKey('ap_3', true)
        const detach = useAppSidebar.getState().attach(key, vi.fn())
        useAppSidebar.getState().set(key, nav)
        detach()
        expect(entries()[key]).toBeUndefined()
        expect(kept.size).toBe(0)
    })

    it('opens unless it was shut', () => {
        expect(sidebarOpen({}, 'ap_4')).toBe(true)
        useAppSidebar.getState().toggle('ap_4')
        expect(sidebarOpen({}, 'ap_4')).toBe(false)
    })
})
