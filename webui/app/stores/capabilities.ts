import { create } from 'zustand'
import { getCapabilities } from '../api/endpoints/utils'
import { isDesktop } from '../api/transport'

type CapabilitiesStore = {
    /** Whether this window has apps: they live on the computer the desktop app runs on. */
    apps: boolean
    /**
     * The capability names this build has (`channel/discord`, `addon/docker`). `null` means the
     * server did not say, as one from before the field: everything counts as there.
     */
    features: string[] | null
    /** The API contract the server speaks; `null` from a server before the field. */
    apiVersion: { major: number; minor: number } | null
    /** The largest file the server accepts, in bytes; `null` for no limit, or when it did not say. */
    maxUploadBytes: number | null
    loaded: boolean
    load: () => Promise<void>
    /** Whether the build has this capability. */
    has: (name: string) => boolean
}

/** Whether `features` has `name`; `null` (the server did not say) has everything. */
export const hasCapability = (features: string[] | null, name: string) => features === null || features.includes(name)

export const useCapabilities = create<CapabilitiesStore>()((set, get) => ({
    apps: isDesktop,
    features: null,
    apiVersion: null,
    maxUploadBytes: null,
    loaded: false,
    load: async () => {
        try {
            const capabilities = await getCapabilities()
            const features = Array.isArray(capabilities?.features) ? capabilities.features : null
            set({ features, apiVersion: capabilities?.api_version ?? null, maxUploadBytes: capabilities?.max_upload_bytes ?? null, loaded: true })
        } catch {
            // A server from before this route has every build feature it ever had.
            set({ features: null, apiVersion: null, maxUploadBytes: null, loaded: true })
        }
    },
    has: (name) => hasCapability(get().features, name),
}))

/** Whether this build has the capability; a control that needs it renders nothing without it. */
export const useCapability = (name: string): boolean =>
    useCapabilities((s) => hasCapability(s.features, name))
