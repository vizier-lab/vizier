import { create } from 'zustand'
import {
    createApp,
    createAppFromPage,
    deleteApp,
    getApp,
    listApps,
    setAppDriver,
    setAppVersion,
    updateApp,
    type AppDetail,
    type AppFromPage,
    type AppSummary,
    type AppUpdate,
    type NewApp,
} from '../api/endpoints/apps'
import { emitAppData, type AppEvent } from '../lib/apps/events'

/** How often the rail's list is read again while the tab is visible. */
const REFRESH_MS = 15_000

/** What a new app is named from: nothing, or a page drawn in a chat, with its title. */
export type Naming = { title: string; page?: Omit<AppFromPage, 'name' | 'icon'> }

type AppsStore = {
    /** The person's apps, oldest first. Kept on a failed read rather than blanked. */
    apps: AppSummary[]
    loaded: boolean
    details: Record<string, AppDetail>
    /** Apps that could not be read, with why: not found, or another person's. */
    missing: Record<string, string>
    /** Each app page's state as last saved from a tab, by app id (`vizier.state`). */
    pageStates: Record<string, { state: unknown; seq: number }>
    onPageState: (appId: string, state: unknown, seq: number) => void
    /** The new app being named, while its dialog is open. */
    naming: Naming | null
    name: (naming: Naming | null) => void
    refresh: () => Promise<void>
    load: (appId: string) => Promise<AppDetail | null>
    create: (app: NewApp) => Promise<AppDetail>
    addFromPage: (page: AppFromPage) => Promise<AppDetail>
    update: (appId: string, patch: AppUpdate) => Promise<AppDetail>
    runVersion: (appId: string, version: number) => Promise<AppDetail>
    setDriver: (appId: string, agentId: string | null) => Promise<AppDetail>
    /** Delete the app for good. The caller leaves its page. */
    remove: (appId: string) => Promise<void>
    /** Something the server pushed about an app. */
    onEvent: (event: AppEvent) => void
    /** Polls while the tab is visible; returns a stop function. */
    start: () => () => void
}

/** The apps this tab is removing. */
const removing = new Set<string>()

const summaryOf = (detail: AppDetail): AppSummary => ({
    id: detail.id,
    name: detail.name,
    icon: detail.icon,
    draft: detail.draft,
    driver: detail.driver,
    badge: detail.badge,
    locked: detail.locked,
    status: detail.status,
    created_at: detail.created_at,
    updated_at: detail.updated_at,
})

export const useApps = create<AppsStore>()((set, get) => {
    /** Takes the server's answer for one app into the detail and the list. */
    const hold = (detail: AppDetail) => {
        set((cur) => {
            const summary = summaryOf(detail)
            const listed = cur.apps.some((a) => a.id === detail.id)
            const { [detail.id]: _gone, ...missing } = cur.missing
            return {
                details: { ...cur.details, [detail.id]: detail },
                apps: listed ? cur.apps.map((a) => (a.id === detail.id ? summary : a)) : [...cur.apps, summary],
                missing,
            }
        })
        return detail
    }
    const patch = (appId: string, change: Partial<AppSummary>) =>
        set((cur) => ({
            apps: cur.apps.map((a) => (a.id === appId ? { ...a, ...change } : a)),
            details: cur.details[appId] ? { ...cur.details, [appId]: { ...cur.details[appId], ...change } } : cur.details,
        }))
    const forget = (appId: string) =>
        set((cur) => {
            const { [appId]: _gone, ...details } = cur.details
            const { [appId]: _state, ...pageStates } = cur.pageStates
            return { apps: cur.apps.filter((a) => a.id !== appId), details, pageStates }
        })

    return {
        apps: [],
        loaded: false,
        details: {},
        missing: {},
        pageStates: {},
        naming: null,
        name: (naming) => set({ naming }),

        onPageState: (appId, state, seq) =>
            set((cur) => {
                const held = cur.pageStates[appId]
                if (held && held.seq >= seq) return cur
                return { pageStates: { ...cur.pageStates, [appId]: { state, seq } } }
            }),

        refresh: async () => {
            try {
                const apps = (await listApps()) ?? []
                set({ apps, loaded: true })
            } catch {
                set({ loaded: true })
            }
        },

        load: async (appId) => {
            try {
                return hold(await getApp(appId))
            } catch (e) {
                const message = e instanceof Error ? e.message : String(e)
                set((cur) => ({ missing: { ...cur.missing, [appId]: message } }))
                return null
            }
        },

        create: async (app) => hold(await createApp(app)),
        addFromPage: async (page) => hold(await createAppFromPage(page)),
        update: async (appId, change) => hold(await updateApp(appId, change)),
        runVersion: async (appId, version) => hold(await setAppVersion(appId, version)),
        setDriver: async (appId, agentId) => hold(await setAppDriver(appId, agentId)),
        remove: async (appId) => {
            removing.add(appId)
            try {
                await deleteApp(appId)
                forget(appId)
            } finally {
                removing.delete(appId)
            }
        },

        onEvent: (event) => {
            switch (event.type) {
                case 'data':
                    emitAppData(event.appId, event.tables)
                    return
                case 'badge':
                    patch(event.appId, { badge: event.badge })
                    return
                case 'lock':
                    patch(event.appId, { locked: event.locked })
                    return
                // A new version can rename the app, and a new driver changes what it can do.
                case 'version':
                case 'driver':
                case 'changed':
                    void get().load(event.appId)
                    return
                case 'removed':
                    // This tab's own removal is handled where it was asked for.
                    if (removing.has(event.appId)) return
                    forget(event.appId)
                    set((cur) => ({ missing: { ...cur.missing, [event.appId]: 'removed' } }))
                    return
            }
        },

        start: () => {
            void get().refresh()
            const timer = window.setInterval(() => {
                if (!document.hidden) void get().refresh()
            }, REFRESH_MS)
            return () => window.clearInterval(timer)
        },
    }
})
