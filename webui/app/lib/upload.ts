import type { VizierAttachment } from '../api/frames'
import { transport, type UploadInit } from '../api/transport'

/** The file's bytes as base64, which is how an app's files are added. */
export function fileToBase64(file: Blob): Promise<string> {
    return new Promise((resolve, reject) => {
        const reader = new FileReader()
        reader.onload = () => resolve(String(reader.result).split(',')[1] ?? '')
        reader.onerror = () => reject(reader.error ?? new Error('could not read the file'))
        reader.readAsDataURL(file)
    })
}

/** Uploads a file, as it is read: however large, it is never held in memory here. */
export async function uploadFile(file: File, init?: UploadInit): Promise<VizierAttachment> {
    const form = new FormData()
    form.append('file', file, file.name)
    const res = await transport.upload<{ url: string }>('/files/upload', form, init)
    return { filename: file.name, content: { local: res.url } }
}

/** "Over the 25 MB limit" for a file larger than `limit` bytes; nothing for one that may go. */
export function overLimit(size: number, limit: number | null): string | undefined {
    return limit !== null && size > limit ? `Over the ${Math.round(limit / MB)} MB limit` : undefined
}

const MB = 1024 * 1024

/** "12 KB", "3.4 MB" */
export function fileSize(bytes: number): string {
    if (bytes < 1024) return `${bytes} B`
    if (bytes < MB) return `${Math.round(bytes / 1024)} KB`
    return `${(bytes / MB).toFixed(1)} MB`
}

/** "1.2 of 4.8 MB": both in the unit of the whole, so only one number moves. */
export function sentOf(sent: number, total: number): string {
    if (total < 1024) return `${sent} of ${total} B`
    if (total < MB) return `${Math.round(sent / 1024)} of ${Math.round(total / 1024)} KB`
    const mb = (bytes: number) => (total < 100 * MB ? (bytes / MB).toFixed(1) : String(Math.round(bytes / MB)))
    return `${mb(sent)} of ${mb(total)} MB`
}
