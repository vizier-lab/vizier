import { createContext, useContext, useEffect, useState } from 'react'
import { scopeKey, type Scope } from '../../lib/projects'
import { useMobile } from '../../lib/useMobile'
import { NO_WORKSPACE, useProjects, viewOf, type Workspace, type WorkspaceView } from '../../stores/projects'

export type Here = { scope: Scope; agentName: string }

/** The conversation whose workspace is on screen. */
export const WorkspaceContext = createContext<Here | null>(null)

export function useWorkspace(): Here & { view: WorkspaceView; workspace: Workspace } {
    const here = useContext(WorkspaceContext)
    if (!here) throw new Error('useWorkspace needs a WorkspaceContext')
    const key = scopeKey(here.scope)
    const view = useProjects((s) => viewOf(s.views, key))
    const workspace = useProjects((s) => s.workspaces[key] ?? NO_WORKSPACE)
    return { ...here, view, workspace }
}

/** Opens a file from the project panel. On a phone the panel covers the page, so it makes way for the file. */
export function useShowFromPanel() {
    const phone = useMobile()
    const { show, view } = useProjects.getState()
    return (...file: Parameters<typeof show>) => {
        show(...file)
        if (phone) view(file[0], { side: null })
    }
}

type Loaded<T> = { value: T | null; error: string | null; loading: boolean }

/**
 * Reads something of the folder, and again when `key` changes. What was read stays on screen until the
 * next answer when only the folder's version moved, so a reader keeps their place.
 */
export function useRead<T>(what: string, version: number, readIt: () => Promise<T>): Loaded<T> {
    const [held, setHeld] = useState<{ what: string; value: T | null; error: string | null } | null>(null)
    useEffect(() => {
        let alive = true
        readIt().then(
            (value) => alive && setHeld({ what, value, error: null }),
            (e: unknown) => alive && setHeld({ what, value: null, error: e instanceof Error ? e.message : 'It could not be read.' })
        )
        return () => {
            alive = false
        }
    }, [what, version]) // eslint-disable-line react-hooks/exhaustive-deps
    const mine = held?.what === what ? held : null
    return { value: mine?.value ?? null, error: mine?.error ?? null, loading: !mine }
}

export const baseName = (path: string) => path.slice(path.lastIndexOf('/') + 1)
export const dirName = (path: string) => (path.includes('/') ? path.slice(0, path.lastIndexOf('/')) : '')
