// The sidebar each app's page describes. The window keeps the last one of each app, so it is
// there while the page starts again; a test run's is its own and is forgotten with the run.

import type { AppSidebarDescription, AppSidebarEvent } from '@vizier/design'
import { create } from 'zustand'
import { parseSidebar } from '../lib/apps/sidebar'
import { read, write } from '../lib/remember'

const TEST = 'test:'
const kept = (key: string) => (key.startsWith(TEST) ? undefined : `vizier.app.sidebar.${key}`)
const openKey = (appId: string) => `vizier.app.sidebarOpen.${appId}`

export const sidebarKey = (appId: string, testing = false) => (testing ? `${TEST}${appId}` : appId)

export type SidebarEntry = {
    /** `undefined` until the page has said, `null` when it has none. */
    description?: AppSidebarDescription | null
    /** This run of the page has said what is in it, so it can be pressed. */
    live: boolean
    /** Tells the page of a use of it; absent while no frame is listening. */
    send?: (event: AppSidebarEvent) => void
}

type Store = {
    entries: Record<string, SidebarEntry>
    /** Whether each app's sidebar is open; one not here is what was remembered, else open. */
    open: Record<string, boolean>
    /** Where the app's menu goes while its sidebar shows. */
    menuHost: HTMLElement | null
    /** The window can't hold the sidebar beside the open app and its chat. */
    cramped: boolean
    setCramped: (cramped: boolean) => void
    /** Takes what a page described; returns what was left out, and why. */
    set: (key: string, value: unknown) => string[]
    /** A frame listens; returns what stops it. */
    attach: (key: string, send: (event: AppSidebarEvent) => void) => () => void
    toggle: (appId: string) => void
    setMenuHost: (menuHost: HTMLElement | null) => void
}

const remembered = new Map<string, AppSidebarDescription | null>()

/** What was last described under `key` on this computer. */
function last(key: string): AppSidebarDescription | null {
    const name = kept(key)
    if (!name) return null
    if (!remembered.has(key)) remembered.set(key, parseSidebar(read<unknown>(name, null)).sidebar ?? null)
    return remembered.get(key)!
}

export const sidebarOf = (entries: Record<string, SidebarEntry>, key: string): AppSidebarDescription | null =>
    entries[key]?.description !== undefined ? entries[key].description! : last(key)

export const sidebarOpen = (open: Record<string, boolean>, appId: string) => open[appId] ?? read<boolean>(openKey(appId), true)

export const useAppSidebar = create<Store>()((set, get) => {
    const change = (key: string, next: (entry: SidebarEntry) => SidebarEntry | undefined) =>
        set((s) => {
            const entry = next(s.entries[key] ?? { live: false })
            const { [key]: _gone, ...rest } = s.entries
            return { entries: entry ? { ...rest, [key]: entry } : rest }
        })
    return {
        entries: {},
        open: {},
        menuHost: null,
        cramped: false,
        setCramped: (cramped) => set({ cramped }),
        set: (key, value) => {
            const { sidebar, problems } = parseSidebar(value)
            if (sidebar === undefined) return problems
            const name = kept(key)
            if (name) {
                write(name, sidebar ?? undefined)
                remembered.set(key, sidebar)
            }
            change(key, (entry) => ({ ...entry, description: sidebar, live: true }))
            return problems
        },
        attach: (key, send) => {
            change(key, (entry) => ({ ...entry, send, live: false }))
            return () =>
                change(key, (entry) => {
                    if (entry.send !== send) return entry
                    return kept(key) ? { ...entry, send: undefined, live: false } : undefined
                })
        },
        toggle: (appId) => {
            const next = !sidebarOpen(get().open, appId)
            write(openKey(appId), next)
            set((s) => ({ open: { ...s.open, [appId]: next } }))
        },
        setMenuHost: (menuHost) => set({ menuHost }),
    }
})
