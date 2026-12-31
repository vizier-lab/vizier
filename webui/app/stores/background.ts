import type { BackdropSpec } from '@vizier/design'
import { nanoid } from 'nanoid'
import { create } from 'zustand'
import { NO_BACKGROUND, readBackground, type Background, type OwnPicture } from '../lib/background'
import { pictureStore } from '../lib/pictureStore'
import { preparePicture } from '../lib/preparePicture'
import { toast } from './toasts'

const KEY = 'vizier.background'

type BackgroundStore = Background & {
    /** The kept picture's bytes, and an address to draw them from. */
    file: Blob | null
    src: string | null
    /** The browser has cleared the picture the settings name. */
    lost: boolean

    init: () => () => void
    /** Changes how it is shown, or what is. The picture itself goes through `use` and `remove`. */
    set: (change: Partial<Omit<Background, 'picture'>>) => void
    /** Keeps a file as the person's picture and shows it. Throws with why it can't be used. */
    use: (file: File) => Promise<void>
    /** Deletes the person's picture. */
    remove: () => void
}

function stored(): Background {
    try {
        return readBackground(localStorage.getItem(KEY))
    } catch {
        return NO_BACKGROUND
    }
}

function save(background: Background): boolean {
    const { shown, picture, where, dots, strength, play, x, y } = background
    try {
        localStorage.setItem(KEY, JSON.stringify({ shown, picture, where, dots, strength, play, x, y }))
        return true
    } catch {
        return false
    }
}

export const useBackground = create<BackgroundStore>()((set, get) => {
    const hold = (file: Blob | null) => {
        const { src } = get()
        if (src) URL.revokeObjectURL(src)
        set({ file, src: file && URL.createObjectURL(file) })
    }

    /** Reads the kept picture's bytes, unless they are already here. */
    const loadPicture = async (before?: OwnPicture | null) => {
        const { picture, file } = get()
        if (!picture) return hold(null)
        if (file && before?.id === picture.id) return
        const found = await pictureStore.get(picture.id).catch(() => null)
        // Another picture was chosen while this one was read.
        if (get().picture?.id !== picture.id) return
        hold(found)
        set({ lost: !found })
    }

    const change = (next: Partial<Background>) => {
        set(next)
        if (!save(get())) toast.error("Your background couldn't be saved in this browser.")
    }

    return {
        ...(typeof window === 'undefined' ? NO_BACKGROUND : stored()),
        file: null,
        src: null,
        lost: false,

        init: () => {
            void loadPicture()
            const onStorage = (e: StorageEvent) => {
                if (e.key !== null && e.key !== KEY) return
                const before = get().picture
                set(stored())
                void loadPicture(before)
            }
            window.addEventListener('storage', onStorage)
            return () => window.removeEventListener('storage', onStorage)
        },

        set: (next) => {
            if (next.shown === 'picture' && !get().picture) return
            change(next)
        },

        use: async (file) => {
            const ready = await preparePicture(file)
            const picture: OwnPicture = {
                id: nanoid(),
                name: file.name,
                type: ready.file.type,
                size: ready.file.size,
                width: ready.width,
                height: ready.height,
                moving: ready.moving,
            }
            try {
                await pictureStore.put(picture.id, ready.file)
            } catch {
                throw new Error('This browser has no room for that picture, or doesn’t keep files.')
            }
            const old = get().picture
            hold(ready.file)
            set({ lost: false })
            change({ picture, shown: 'picture', x: 0.5, y: 0.5 })
            if (old) void pictureStore.delete(old.id).catch(() => {})
        },

        remove: () => {
            const { picture, shown } = get()
            if (!picture) return
            hold(null)
            set({ lost: false })
            change({ picture: null, shown: shown === 'picture' ? 'none' : shown })
            void pictureStore.delete(picture.id).catch(() => {})
        },
    }
})

/** What the pages draw, or null for the plain page. */
export function backdropOf({ shown, picture, dots, strength, play, x, y, src, file }: Omit<Background, 'where'> & { src: string | null; file: Blob | null }): BackdropSpec | null {
    if (shown === 'none') return null
    if (shown !== 'picture') return { scene: shown, strength, play }
    if (!picture || !src) return null
    return { picture: { src, width: picture.width, height: picture.height, moving: picture.moving, file: file ?? undefined }, dots, position: { x, y }, strength, play }
}
