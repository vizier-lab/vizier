import { create } from 'zustand'
import { getCapabilities } from '../api/endpoints/utils'

type CapabilitiesStore = {
    /** Whether this instance has apps. `false` until the server says otherwise. */
    apps: boolean
    loaded: boolean
    load: () => Promise<void>
}

export const useCapabilities = create<CapabilitiesStore>()((set) => ({
    apps: false,
    loaded: false,
    load: async () => {
        try {
            const capabilities = await getCapabilities()
            set({ apps: !!capabilities?.apps, loaded: true })
        } catch {
            // A server from before this route has no apps either.
            set({ apps: false, loaded: true })
        }
    },
}))
