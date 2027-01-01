import { create } from 'zustand'
import { transport } from '../api/transport'
import type { AppFilePreview } from '../api/transport/common'

export const IMPORT_APP_PATH = '/import-app'

/** The app file being imported; held in memory and let go of once the page is left. */
export type HeldApp =
    | { stage: 'none' }
    | { stage: 'reading'; file: File }
    | { stage: 'failed'; file: File; reason: string }
    | { stage: 'ready'; file: File; id: string; preview: AppFilePreview }

type AppImport = {
    held: HeldApp
    /** A file chosen while another was already read, until the person says to replace it. */
    pending?: File
    /** Reads the file, or asks first when one is already read. */
    choose: (file: File) => void
    open: (file: File) => Promise<void>
    drop: () => void
}

let reading: AbortController | undefined

const letGo = (held: HeldApp) => {
    if (held.stage === 'ready') void transport.desktop?.appImport.discard(held.id)
}

export const useAppImport = create<AppImport>()((set, get) => ({
    held: { stage: 'none' },
    choose: (file) => {
        if (get().held.stage === 'ready') set({ pending: file })
        else void get().open(file)
    },
    open: async (file) => {
        reading?.abort()
        const mine = (reading = new AbortController())
        letGo(get().held)
        set({ held: { stage: 'reading', file }, pending: undefined })
        try {
            const desktop = transport.desktop
            if (!desktop) throw new Error('Apps are part of the desktop app.')
            const { id, preview } = await desktop.appImport.inspect(file, mine.signal)
            // Replaced or let go of meanwhile: nobody will ask for it.
            if (mine.signal.aborted) return void desktop.appImport.discard(id)
            set({ held: { stage: 'ready', file, id, preview } })
        } catch (e) {
            if (mine.signal.aborted) return
            set({ held: { stage: 'failed', file, reason: e instanceof Error ? e.message : 'It couldn’t be read.' } })
        }
    },
    drop: () => {
        reading?.abort()
        letGo(get().held)
        set({ held: { stage: 'none' }, pending: undefined })
    },
}))
