import { create } from 'zustand'
import { transport, transportReady, type DesktopState, type UpdateInfo } from '../api/transport'
import { errorText } from '../lib/desktop'
import { confirmEnding } from './ending'
import { useRemote } from './remote'
import type { UpdateInstall } from '../lib/updateInstall'

type DesktopStore = {
    /** Whether this window is the desktop app. Known once the transport is chosen. */
    desktop: boolean
    /** The transport has been chosen (the desktop module loads lazily). */
    ready: boolean
    state: DesktopState | null
    update: UpdateInfo | null
    /** The update being installed, or the last one that failed; null when none. */
    install: UpdateInstall | null
    /** Downloads, installs and relaunches. A second call while one runs does nothing. */
    installUpdate: (version?: string) => Promise<void>
    /** Starts listening to the shell; idempotent. */
    init: () => void
}

let started = false

export const useDesktop = create<DesktopStore>()((set, get) => ({
    desktop: false,
    ready: false,
    state: null,
    update: null,
    install: null,
    installUpdate: async (version) => {
        const shell = transport.desktop
        const current = get().install
        if (!shell || (current && current.progress.stage !== 'failed')) return
        if (!(await confirmEnding({ kind: 'update' }))) return
        set({ install: { version, progress: { stage: 'starting' } } })
        try {
            await shell.updateInstall((progress) => {
                set({ install: { version, progress } })
                // The download may take a while or fail; the other devices keep this computer until then.
                if (progress.stage === 'installing') void useRemote.getState().turnOffAll()
            })
            // Resolving without a relaunch means the server offered nothing after all.
            set({ install: null })
        } catch (e) {
            set({ install: { version, progress: { stage: 'failed', error: errorText(e, 'The update could not be installed.') } } })
        }
    },
    init: () => {
        if (started || typeof window === 'undefined') return
        started = true
        // A failure to load the desktop transport or to reach the shell must show as an error:
        // a blank window gives the person nothing to report.
        const fail = (error: unknown) =>
            set({ desktop: true, ready: true, state: { state: 'failed', detail: { error: String(error) } } })
        transportReady
            .then(async () => {
                const shell = transport.desktop
                if (!shell) {
                    set({ ready: true })
                    return
                }
                set({ desktop: true, ready: true })
                await shell.onState((state) => set({ state }))
                await shell.onUpdate((update) => set({ update: update.available ? update : null }))
                set({ state: await shell.state() })
            })
            .catch(fail)
    },
}))
