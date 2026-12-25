import { create } from 'zustand'
import { transport, transportReady, type Account, type AccountsView } from '../api/transport'
import { errorText } from '../lib/desktop'
import { endRemote } from './ending'
import { toast } from './toasts'

export type AccountDialog = { kind: 'add' } | { kind: 'sign_in'; id: string } | null

type AccountsStore = AccountsView & {
    /** The list has been read once; before that nothing is decided about first run. */
    loaded: boolean
    /** The first-run choice stays up while it finishes, even once an account is active. */
    firstRun: boolean
    /** The account being opened, for the "Opening …" veil. */
    switching: string | null
    dialog: AccountDialog
    endFirstRun: () => void
    openDialog: (dialog: AccountDialog) => void
    /**
     * Opens another account where it was left. A signed-out one asks for its password first; the
     * window reloads on the new account, so nothing of the old one stays in memory.
     */
    switchTo: (id: string) => Promise<void>
    /** Starts listening to the shell; idempotent, and does nothing outside the desktop app. */
    init: () => void
}

let started = false

/** Where the window goes after a switch: the account's last page, or Home. */
export function landing(route: string | null | undefined): string {
    return route && route.startsWith('/') && !route.startsWith('//') ? route : '/'
}

export const useAccounts = create<AccountsStore>()((set, get) => ({
    active: null,
    accounts: [],
    loaded: false,
    firstRun: false,
    switching: null,
    dialog: null,
    endFirstRun: () => set({ firstRun: false }),
    openDialog: (dialog) => set({ dialog }),
    switchTo: async (id) => {
        const shell = transport.desktop
        if (!shell || get().switching || id === get().active) return
        const account = get().accounts.find((a) => a.id === id)
        if (account?.status === 'signed_out') return set({ dialog: { kind: 'sign_in', id } })
        if (!(await endRemote({ kind: 'switch', to: account?.label ?? 'that account' }))) return
        if (get().switching) return
        set({ switching: id })
        try {
            const { route } = await shell.accounts.switch(id)
            location.replace(landing(route))
        } catch (e) {
            set({ switching: null })
            if ((e as { code?: string } | null)?.code === 'signed_out') set({ dialog: { kind: 'sign_in', id } })
            else toast.error('That account didn’t open', errorText(e, 'Something went wrong.'))
        }
    },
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

/** One remembered page per second at most: navigation can be quick, the file write isn't free. */
export function routeRecorder(save: (route: string) => void, every = 1000) {
    let last = 0
    let pending: string | null = null
    let timer: ReturnType<typeof setTimeout> | null = null
    return (route: string) => {
        const now = Date.now()
        if (now - last >= every) {
            last = now
            save(route)
            return
        }
        pending = route
        if (timer) return
        timer = setTimeout(() => {
            timer = null
            last = Date.now()
            if (pending) save(pending)
            pending = null
        }, every - (now - last))
    }
}
