import { create } from 'zustand'
import { transport, transportReady, type Account, type AccountsView } from '../api/transport'

type AccountsStore = AccountsView & {
    /** The list has been read once; before that nothing is decided about first run. */
    loaded: boolean
    /** The first-run choice stays up while it finishes, even once an account is active. */
    firstRun: boolean
    endFirstRun: () => void
    /** Starts listening to the shell; idempotent, and does nothing outside the desktop app. */
    init: () => void
}

let started = false

export const useAccounts = create<AccountsStore>()((set) => ({
    active: null,
    accounts: [],
    loaded: false,
    firstRun: false,
    endFirstRun: () => set({ firstRun: false }),
    init: () => {
        if (started || typeof window === 'undefined') return
        started = true
        void transportReady.then(async () => {
            const shell = transport.desktop
            if (!shell) return set({ loaded: true })
            await shell.accounts.onChange((view) => set(view))
            try {
                const view = await shell.accounts.list()
                set({ ...view, loaded: true, firstRun: view.active === null })
            } catch {
                // An older shell without accounts: This computer, as before.
                set({ loaded: true, active: 'local' })
            }
        })
    },
}))

export const activeAccount = (v: AccountsView): Account | undefined => v.accounts.find((a) => a.id === v.active)
