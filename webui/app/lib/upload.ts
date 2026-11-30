import { api, request } from '../api/client'
import type { VizierAttachment } from '../api/frames'

/** 25 MiB of file, the limit the composer attaches under. The server has no cap of its own on
 * `/files/upload` yet; the apps route caps its body at 36 MiB, which is 25 MiB in base64. */
export const MAX_UPLOAD_BYTES = 25 * 1024 * 1024

/** The file's bytes as base64, which is how `/files/upload` takes them. */
export function fileToBase64(file: Blob): Promise<string> {
    return new Promise((resolve, reject) => {
        const reader = new FileReader()
        reader.onload = () => resolve(String(reader.result).split(',')[1] ?? '')
        reader.onerror = () => reject(reader.error ?? new Error('could not read the file'))
        reader.readAsDataURL(file)
    })
}

export async function uploadFile(file: File, signal?: AbortSignal): Promise<VizierAttachment> {
    const res = await request<{ url: string }>(
        'POST',
        '/files/upload',
        { file: await fileToBase64(file), filename: file.name },
        { signal }
    )
    return { filename: file.name, content: { local: res.url } }
}

/** Uploads a file and answers its id, which a Workspace message refers to it by. */
export async function uploadFileId(file: File): Promise<string> {
    const res = await api.post<{ file_id: string }>('/files/upload', { file: await fileToBase64(file), filename: file.name })
    return res.file_id
}

/** "12 KB", "3.4 MB" */
export function fileSize(bytes: number): string {
    if (bytes < 1024) return `${bytes} B`
    if (bytes < 1024 * 1024) return `${Math.round(bytes / 1024)} KB`
    return `${(bytes / 1024 / 1024).toFixed(1)} MB`
}

/** How one file of a batch ended. */
export type UploadOutcome = {
    id: number
    /** The uploaded attachment, when the file made it. */
    attachment?: VizierAttachment
    /** Why it didn't, when it didn't. */
    reason?: string
}

/**
 * Uploads each file on its own, so one that fails doesn't take the whole batch down with it.
 * A file whose upload was called off ends without a reason: it was taken out on purpose.
 */
export async function uploadEach(
    files: { id: number; file: File; signal: AbortSignal }[],
    start: (file: File, signal: AbortSignal) => Promise<VizierAttachment>
): Promise<UploadOutcome[]> {
    const results = await Promise.allSettled(files.map((f) => start(f.file, f.signal)))
    return results.map((result, i) => {
        const id = files[i].id
        if (result.status === 'fulfilled') return { id, attachment: result.value }
        if (isAbort(result.reason)) return { id }
        return { id, reason: message(result.reason) }
    })
}

function isAbort(reason: unknown): boolean {
    return typeof reason === 'object' && reason !== null && (reason as { name?: string }).name === 'AbortError'
}

function message(reason: unknown): string {
    return reason instanceof Error ? reason.message : String(reason)
}
