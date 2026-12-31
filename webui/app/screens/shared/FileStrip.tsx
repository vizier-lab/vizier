import { AttachmentStrip, DrawingCard, FileCard, type FileCardPreview } from '@vizier/design'
import { useEffect, useRef, useState, type RefObject } from 'react'
import { transport } from '../../api/transport'
import { downloadFile } from '../../lib/download'
import { Focus } from '../../lib/motion'
import { loadPicture, ORIGINAL_LIMIT } from '../../lib/pictures'
import { fileSize } from '../../lib/upload'
import { useNear } from '../../lib/useNear'
import { useReplyAbout } from './references'
import { FilePreviewModal, parseCsv, type PreviewFile } from './FilePreviewModal'

/** A file to show on a card, wherever it is kept. */
export type StripFile = {
    key: string
    name: string
    /** Bytes, when known. */
    size?: number
    mimeType?: string
    /** Where its bytes are under the API, for the transport; null for one that isn't ours to fetch. */
    path: string | null
    /** An address an `<img>` can load as it is, for a picture with no `path`. */
    src?: string | null
    /** It can't be reached (an artifact that has gone). */
    failed?: boolean
}

const EXT = (name: string) => name.split('.').pop()?.toLowerCase() ?? ''
const IMAGE = new Set(['png', 'jpg', 'jpeg', 'gif', 'webp', 'svg', 'avif'])
const TEXT = new Set(['md', 'txt', 'json', 'log', 'yaml', 'yml', 'toml'])
const MIME: Record<string, string> = { csv: 'text/csv', md: 'text/markdown', txt: 'text/plain', json: 'application/json', pdf: 'application/pdf' }

/** How much of a text file a card reads: a few lines are all it shows. */
const HEAD_BYTES = 2048

export type Kind = 'image' | 'table' | 'lines' | 'pdf' | 'none'

export function kindOf(f: StripFile): Kind {
    const ext = EXT(f.name)
    const mime = f.mimeType ?? ''
    if (IMAGE.has(ext) || mime.startsWith('image/')) return 'image'
    if (ext === 'csv' || mime === 'text/csv') return 'table'
    if (ext === 'pdf' || mime === 'application/pdf') return 'pdf'
    if (TEXT.has(ext) || mime.startsWith('text/') || mime === 'application/json') return 'lines'
    return 'none'
}

export function mimeOf(f: StripFile): string {
    const ext = EXT(f.name)
    return f.mimeType || (IMAGE.has(ext) ? `image/${ext}` : (MIME[ext] ?? 'application/octet-stream'))
}

/** What a card draws of its file: fetched once, through the transport, only as much as it shows. */
export function usePreview(f: StripFile, kind: Kind, wanted = true): { preview?: FileCardPreview; loading: boolean } {
    const [preview, setPreview] = useState<FileCardPreview | undefined>(kind === 'image' && !f.path && f.src ? { kind: 'image', src: f.src } : undefined)
    const [loading, setLoading] = useState(wanted && kind === 'image' && !f.failed && !!f.path)
    useEffect(() => {
        if (!wanted || f.failed || !f.path) return
        if (kind !== 'image' && kind !== 'table' && kind !== 'lines') return
        let alive = true
        const stop = new AbortController()
        let revoke: string | null = null
        setLoading(true)
        const path = f.path
        const read =
            kind === 'image'
                ? loadPicture({ name: f.name, size: f.size, path }, 'card', { limit: ORIGINAL_LIMIT, signal: stop.signal }).then((blob) => {
                      if (!blob || !alive) return undefined
                      revoke = URL.createObjectURL(blob)
                      return { kind: 'image', src: revoke } as FileCardPreview
                  })
                : transport.fetchFile(path, { range: [0, HEAD_BYTES - 1] }).then(async (r) => {
                      if (!r.ok) throw new Error(String(r.status))
                      const text = await r.text()
                      return (kind === 'table' ? { kind: 'table', rows: parseCsv(text).slice(0, 6) } : { kind: 'lines', text }) as FileCardPreview
                  })
        read.then((p) => alive && setPreview(p))
            // A preview that can't be read leaves the card showing the file's name.
            .catch(() => undefined)
            .finally(() => alive && setLoading(false))
        return () => {
            alive = false
            stop.abort()
            if (revoke) URL.revokeObjectURL(revoke)
        }
    }, [f.key, f.path, f.src, kind, wanted])
    return { preview, loading }
}

/** A card in a long gallery: what it draws is read once it is near the screen, and kept from then on. */
export function useFileCard(f: StripFile): { ref: RefObject<HTMLDivElement | null>; preview?: FileCardPreview; loading: boolean } {
    const ref = useRef<HTMLDivElement>(null)
    const near = useNear(ref)
    return { ref, ...usePreview(f, kindOf(f), near) }
}

function Card({ file, onOpen, onDownload, onReply, opens, drawnBy }: { file: StripFile; drawnBy?: string; onOpen: () => void; onDownload: () => void; onReply?: () => void; opens: boolean }) {
    const kind = kindOf(file)
    const { preview, loading } = usePreview(file, kind)
    return (
        <FileCard
            name={file.name}
            size={file.size != null && file.size > 0 ? fileSize(file.size) : undefined}
            preview={preview}
            loading={loading}
            failed={file.failed}
            action={opens ? 'open' : 'download'}
            onOpen={opens ? onOpen : onDownload}
            onReply={onReply}
            drawnBy={drawnBy}
        />
    )
}

/**
 * Files as one row of cards: what a person sent, or what the agent saved while it worked.
 * A press opens the preview, which offers the download for a file it can't draw. `drawing` pictures the
 * agent has not finished hold their places at the start, where the newest go; each then shows through its own dots.
 */
export function FileStrip({ files, drawing = 0, agentId }: { files: StripFile[]; drawing?: number; agentId?: string }) {
    // By key: a file that arrives while one is open moves the others along.
    const [open, setOpen] = useState<string | null>(null)
    const replyAbout = useReplyAbout()
    // Cards already here when the row was first drawn are simply drawn; later ones come into focus.
    const first = useRef<Set<string> | null>(null)
    if (first.current === null) first.current = new Set(files.map((f) => f.key))
    // Pictures that arrived while one was being drawn took its place, by key.
    const places = useRef({ waiting: 0, known: new Set(first.current), taken: new Set<string>() })
    for (const f of files) {
        if (places.current.known.has(f.key)) continue
        places.current.known.add(f.key)
        if (places.current.waiting > 0 && kindOf(f) === 'image') places.current.taken.add(f.key)
    }
    places.current.waiting = drawing

    if (files.length === 0 && drawing === 0) return null
    const previews: PreviewFile[] = files
        .filter((f) => !f.failed && f.path)
        .map((f) => ({ key: f.key, name: f.name, mimeType: mimeOf(f), size: f.size ?? 0, url: f.path! }))
    const shown = previews.findIndex((p) => p.key === open)

    const download = (f: StripFile) => {
        if (f.path) return void downloadFile(f.path, f.name)
        if (f.src) window.open(f.src, '_blank', 'noopener')
    }

    return (
        <>
            <AttachmentStrip label={files.length === 0 ? 'Pictures being drawn' : files.length === 1 ? '1 file' : `${files.length} files`}>
                {agentId && Array.from({ length: drawing }, (_, i) => <DrawingCard key={`drawing-${i}`} agentId={agentId} />)}
                {files.map((f) => {
                    const at = previews.findIndex((p) => p.key === f.key)
                    const took = places.current.taken.has(f.key)
                    const card = <Card file={f} opens={at >= 0} onOpen={() => setOpen(f.key)} onDownload={() => download(f)} onReply={replyAbout({ name: f.name, path: f.path, gone: f.failed })} drawnBy={took ? agentId : undefined} />
                    return (
                        <Focus key={f.key} instant={took || first.current!.has(f.key)} className="shrink-0">
                            {card}
                        </Focus>
                    )
                })}
            </AttachmentStrip>
            {shown >= 0 && (
                <FilePreviewModal files={previews} index={shown} onIndex={(i) => setOpen(previews[i].key)} onClose={() => setOpen(null)} />
            )}
        </>
    )
}
