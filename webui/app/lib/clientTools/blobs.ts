import { request } from '../../api/client'
import type { BrowserBlob } from '../../api/transport'
import { withFiles, type ClientResultFile } from '../clientTools'

/** A result names at most this many files. */
const MAX_FILES = 10

/** A result with the pictures and downloads the shell handed over, uploaded to the conversation. */
export async function withBlobs(result: unknown, blobs: BrowserBlob[] = []) {
    const files: ClientResultFile[] = []
    for (const blob of blobs.slice(0, MAX_FILES)) {
        try {
            const { file_id } = await request<{ file_id: string }>('POST', '/files/upload', { file: blob.base64, filename: blob.name })
            files.push({ file_id, see: blob.see })
        } catch (err) {
            // The result still stands without the file.
            console.warn(`${blob.name} was not uploaded`, err)
        }
    }
    return files.length ? withFiles(result, files) : result
}
