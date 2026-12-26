import { useEffect, useMemo, useState } from 'react'
import { transport } from '../api/transport'
import { withSize, type PreviewSize } from './fileUrls'

/** A picture as it was sent, bigger than this, isn't worth the download for a card or a message. */
export const ORIGINAL_LIMIT = 8 * 1024 * 1024

/** Kinds the server makes no smaller copy of: asking first would only cost a request. */
const NO_COPY = /\.(svg|avif)$/i

export type PictureFile = {
    name: string
    /** Bytes of the original, when known. */
    size?: number
    /** Where its bytes are under the API. */
    path: string
}

/**
 * A picture's bytes at the size it is drawn, or the original where the server makes no copy of it.
 * `null` when that original is over `limit`.
 */
export async function loadPicture(file: PictureFile, size: PreviewSize, { limit = Infinity, signal }: { limit?: number; signal?: AbortSignal } = {}): Promise<Blob | null> {
    if (!NO_COPY.test(file.name)) {
        const copy = await transport.fetchFile(withSize(file.path, size), { signal })
        if (copy.ok) return copy.blob()
        if (copy.status !== 415) throw new Error(String(copy.status))
    }
    if (file.size != null && file.size > limit) return null
    const original = await transport.fetchFile(file.path, { signal })
    if (!original.ok) throw new Error(String(original.status))
    return original.blob()
}

type Shown = { src?: string; loading: boolean }

/** Pictures drawn in a message: each one loads by itself. A file with no `path` is somebody else's, and drawn from its own address. */
export function usePictures(files: { key: string; name: string; size?: number; path: string | null; src?: string | null; failed?: boolean }[], size: PreviewSize): Shown[] {
    const [shown, setShown] = useState<Record<string, Shown>>({})
    const keys = JSON.stringify(files.map((f) => [f.key, f.path, !!f.failed]))
    useEffect(() => {
        const stop = new AbortController()
        const made: string[] = []
        setShown({})
        for (const f of files) {
            if (f.failed || !f.path) continue
            const path = f.path
            const settle = (src?: string) => !stop.signal.aborted && setShown((all) => ({ ...all, [f.key]: { src, loading: false } }))
            loadPicture({ ...f, path }, size, { limit: ORIGINAL_LIMIT, signal: stop.signal })
                .then((blob) => {
                    if (!blob || stop.signal.aborted) return settle()
                    const src = URL.createObjectURL(blob)
                    made.push(src)
                    settle(src)
                })
                .catch(() => settle())
        }
        return () => {
            stop.abort()
            made.forEach((src) => URL.revokeObjectURL(src))
        }
    }, [keys, size]) // eslint-disable-line react-hooks/exhaustive-deps
    return useMemo(
        () => files.map((f) => (f.failed ? { loading: false } : !f.path ? { src: f.src ?? undefined, loading: false } : (shown[f.key] ?? { loading: true }))),
        [keys, shown], // eslint-disable-line react-hooks/exhaustive-deps
    )
}
