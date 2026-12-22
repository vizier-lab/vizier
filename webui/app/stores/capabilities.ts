import { create } from 'zustand'
import { getCapabilities } from '../api/endpoints/utils'

type CapabilitiesStore = {
    /** Whether this instance has apps. `false` until the server says otherwise. */
    apps: boolean
    /**
     * The capability names this build has (`channel/discord`, `addon/docker`). `null` means the
     * server did not say, as one from before the field: everything counts as there.
     */
    features: string[] | null
    /** The API contract the server speaks; `null` from a server before the field. */
    apiVersion: { major: number; minor: number } | null
    loaded: boolean
    load: () => Promise<void>
    /** Whether the build has this capability. */
    has: (name: string) => boolean
}

/** Whether `features` has `name`; `null` (the server did not say) has everything. */
export const hasCapability = (features: string[] | null, name: string) => features === null || features.includes(name)

export const useCapabilities = create<CapabilitiesStore>()((set, get) => ({
    apps: false,
    features: null,
    apiVersion: null,
    loaded: false,
    load: async () => {
        try {
            const capabilities = await getCapabilities()
            const features = Array.isArray(capabilities?.features) ? capabilities.features : null
            set({ apps: !!capabilities?.apps, features, apiVersion: capabilities?.api_version ?? null, loaded: true })
        } catch {
            // A server from before this route has no apps, and every build feature it ever had.
            set({ apps: false, features: null, apiVersion: null, loaded: true })
        }
    },
    has: (name) => hasCapability(get().features, name),
}))

/** Whether this build has the capability; a control that needs it renders nothing without it. */
export const useCapability = (name: string): boolean =>
    useCapabilities((s) => hasCapability(s.features, name))
