import { api } from '../client'
import type { components } from '../schema'

/** The two cleanup periods in days; null is off. */
export type CleanupSettings = components['schemas']['CleanupSettings']
/** Everything Settings › Cleanup shows. */
export type CleanupStatus = components['schemas']['CleanupStatus']
/** What a run would remove. */
export type CleanupPreview = components['schemas']['CleanupPreview']
/** What a run removed. */
export type CleanupRun = components['schemas']['CleanupRun']
export type SkipReason = components['schemas']['SkipReason']

export const getCleanup = () => api.get<CleanupStatus>('/cleanup')
/** Only where the app keeps the periods (the desktop app); a server's come from its config file. */
export const saveCleanup = (settings: CleanupSettings) => api.put<CleanupStatus>('/cleanup', settings)
export const previewCleanup = (settings: CleanupSettings) => api.post<CleanupPreview>('/cleanup/preview', settings)
/** Waits for the run to end, up to about five minutes. */
export const runCleanup = (settings: CleanupSettings) => api.post<CleanupRun>('/cleanup/run', settings)
