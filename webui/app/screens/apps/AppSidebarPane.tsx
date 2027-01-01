// An app's sidebar in the shell: what its page described, drawn with Vizier's own pieces.

import { AppSidebar, type AppSidebarDescription } from '@vizier/design'
import { useTestRuns } from '../../lib/apps/testRun'
import { sidebarKey, sidebarOf, sidebarOpen, useAppSidebar } from '../../stores/appSidebar'
import { useApps } from '../../stores/apps'

export type SidebarView = {
    /** `null` for an app that has none. */
    description: AppSidebarDescription | null
    /** The person's choice for this app. */
    open: boolean
    /** It has one, it is open and the window has room for it. */
    shown: boolean
    /** The window is too narrow to hold it beside the page and the chat. */
    cramped: boolean
}

export function useSidebarView(appId: string | undefined): SidebarView {
    const testing = useTestRuns((s) => !!(appId && s.runs[appId]))
    const key = sidebarKey(appId ?? '', testing)
    const description = useAppSidebar((s) => (appId ? sidebarOf(s.entries, key) : null))
    const open = useAppSidebar((s) => !!appId && sidebarOpen(s.open, appId))
    const cramped = useAppSidebar((s) => s.cramped)
    return { description, open, cramped, shown: !!description && open && !cramped }
}

export function AppSidebarPane({ appId, header = false, onUsed, className }: {
    appId: string
    /** Holds the app and its menu at the top. */
    header?: boolean
    /** A row was chosen, where that should close what holds the sidebar. */
    onUsed?: () => void
    className?: string
}) {
    const { description } = useSidebarView(appId)
    const testing = useTestRuns((s) => !!s.runs[appId])
    const entry = useAppSidebar((s) => s.entries[sidebarKey(appId, testing)])
    const setMenuHost = useAppSidebar((s) => s.setMenuHost)
    const name = useApps((s) => s.details[appId]?.name)
    if (!description) return null
    return (
        <AppSidebar
            aria-label={name ?? 'App'}
            className={className}
            header={header ? <div ref={setMenuHost} className="shrink-0" /> : undefined}
            description={description}
            disabled={!entry?.live || !entry.send}
            onEvent={(event) => {
                entry?.send?.(event)
                if (event.type === 'select' || event.type === 'add') onUsed?.()
            }}
        />
    )
}
