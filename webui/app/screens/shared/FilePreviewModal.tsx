import { Button, DotGrid, FilePreview, FilePreviewNote, FilterTabs, Modal, Table, TableRow } from '@vizier/design'
import { useEffect, useMemo, useState, type ReactNode } from 'react'
import { transport } from '../../api/transport'
import { downloadFile } from '../../lib/download'
import { loadPicture, SCREEN_EDGE, useThumbs } from '../../lib/pictures'
import { fileSize } from '../../lib/upload'
import { Markdown } from './Markdown'
import { usePromoteAction } from './filePromotion'
import { useReplyAbout } from './references'
import { Audio } from './Players'

/** How much of a text file the preview reads. */
export const PREVIEW_BYTES = 256 * 1024

/** What the preview needs of a file, wherever it is kept (a conversation's upload, an artifact). */
export type PreviewFile = {
    key: string
    name: string
    mimeType: string
    size: number
    /** Path of the bytes under the API, fetched through the transport. */
    url: string
    /** Its bytes are known to be missing: the preview says so without asking for them. */
    gone?: boolean
    /** "4 KB · sent by Archivist": shown beside the name. */
    meta?: string
}

const url = (file: PreviewFile) => file.url
const pictureOf = (file: PreviewFile) => ({ key: file.key, name: file.name, size: file.size, path: url(file) })

/** Minimal CSV parser: quotes, escaped quotes and CRLF. */
export function parseCsv(text: string): string[][] {
    const rows: string[][] = []
    let row: string[] = []
    let cell = ''
    let quoted = false
    for (let i = 0; i < text.length; i++) {
        const c = text[i]
        if (quoted) {
            if (c === '"' && text[i + 1] === '"') (cell += '"'), i++
            else if (c === '"') quoted = false
            else cell += c
        } else if (c === '"') quoted = true
        else if (c === ',') (row.push(cell), (cell = ''))
        else if (c === '\n' || c === '\r') {
            if (c === '\r' && text[i + 1] === '\n') i++
            row.push(cell)
            rows.push(row)
            row = []
            cell = ''
        } else cell += c
    }
    if (cell !== '' || row.length) (row.push(cell), rows.push(row))
    return rows
}

type Loaded = { text: string; partial: boolean; status: number }

async function readText(file: PreviewFile): Promise<Loaded> {
    const res = await transport.fetchFile(url(file), { range: [0, PREVIEW_BYTES - 1] })
    return { text: await res.text(), partial: res.status === 206 && file.size > PREVIEW_BYTES, status: res.status }
}

const SOUND = /\.(mp3|wav|ogg|oga|m4a|opus|flac)$/i
const FILM = /\.(mp4|mov|mkv|m4v|webm)$/i

const kind = (f: PreviewFile) =>
    f.mimeType.startsWith('audio/') || SOUND.test(f.name) ? 'audio' : f.mimeType.startsWith('video/') || FILM.test(f.name) ? 'video' : f.mimeType.startsWith('image/') ? 'image' : f.mimeType === 'application/pdf' || f.name.toLowerCase().endsWith('.pdf') ? 'pdf' : f.mimeType === 'text/csv' || f.name.endsWith('.csv') ? 'csv' : f.name.endsWith('.md') ? 'markdown' : f.mimeType.startsWith('text/') || f.mimeType === 'application/json' ? 'text' : 'none'

type Props = {
    files: PreviewFile[]
    index: number
    onIndex: (i: number) => void
    onClose: () => void
    /** How many there are when `files` holds only those loaded so far. */
    total?: number
    /** The panel behind "i": where a file is from and where it is used. */
    details?: (index: number) => ReactNode
    defaultDetailsOpen?: boolean
}

/** One preview for every file the WebUI keeps: CSV as a sortable table, text, markdown, images, PDFs, sound and video. */
export function FilePreviewModal({ files, index, onIndex, onClose, total, details, defaultDetailsOpen }: Props) {
    const file = files[index]
    const type = kind(file)
    const promote = usePromoteAction(file)
    const reply = useReplyAbout()({ name: file.name, path: file.url, gone: file.gone })
    const [loaded, setLoaded] = useState<Loaded | null>(null)
    const thumbs = useThumbs()
    const [blobUrl, setBlobUrl] = useState<string | null>(null)
    const [failed, setFailed] = useState(false)
    const [view, setView] = useState<'table' | 'raw'>('table')
    // Held here: stepping between a picture and a document swaps the box, which would forget it.
    const [detailsOpen, setDetailsOpen] = useState(defaultDetailsOpen ?? false)
    const [sort, setSort] = useState<{ col: number; dir: 1 | -1 } | null>(null)

    useEffect(() => {
        setLoaded(null)
        setBlobUrl(null)
        setFailed(false)
        setSort(null)
        let revoke: string | null = null
        let alive = true
        if (file.gone) return setFailed(true)
        if (type === 'image') thumbs.want(pictureOf(file))
        if (type === 'image' || type === 'pdf') {
            const read =
                type === 'image'
                    ? // Downloading it or opening it in a tab still gives the original.
                      loadPicture({ name: file.name, size: file.size, path: url(file) }, 'screen')
                    : transport.fetchFile(url(file)).then((r) => {
                          if (!r.ok) throw new Error(String(r.status))
                          return r.blob()
                      })
            read.then((b) => {
                    if (!alive || !b) return
                    // The stored type can be generic; a PDF only opens in the viewer as itself.
                    revoke = URL.createObjectURL(type === 'pdf' ? new Blob([b], { type: 'application/pdf' }) : b)
                    setBlobUrl(revoke)
                })
                .catch(() => alive && setFailed(true))
        } else if (type !== 'none' && type !== 'audio' && type !== 'video') {
            readText(file).then((l) => alive && setLoaded(l)).catch(() => alive && setLoaded({ text: '', partial: false, status: 0 }))
        }
        return () => {
            alive = false
            if (revoke) URL.revokeObjectURL(revoke)
        }
    }, [file.key]) // eslint-disable-line react-hooks/exhaustive-deps

    useEffect(() => {
        const onKey = (e: KeyboardEvent) => {
            // The arrows move inside a field, a player or an open menu before they change the file.
            if ((e.target as Element).closest?.('input, textarea, audio, video, [role="menu"], [role="slider"], [data-zoomed]')) return
            if (e.key === 'ArrowLeft' && index > 0) onIndex(index - 1)
            if (e.key === 'ArrowRight' && index < files.length - 1) onIndex(index + 1)
        }
        window.addEventListener('keydown', onKey)
        return () => window.removeEventListener('keydown', onKey)
    }, [index, files.length, onIndex])

    const rows = useMemo(() => (type === 'csv' && loaded ? parseCsv(loaded.text) : []), [type, loaded])
    const header = rows[0] ?? []
    const body = useMemo(() => {
        const data = rows.slice(1)
        if (!sort) return data
        return [...data].sort((a, b) => {
            const x = a[sort.col] ?? '', y = b[sort.col] ?? ''
            const nx = Number(x), ny = Number(y)
            return (Number.isNaN(nx) || Number.isNaN(ny) ? x.localeCompare(y) : nx - ny) * sort.dir
        })
    }, [rows, sort])

    const download = () => downloadFile(url(file), file.name)

    const note = loaded?.partial ? `first ${Math.round(PREVIEW_BYTES / 1024)} KB` : null
    const gone = failed || (loaded !== null && (loaded.status === 0 || loaded.status >= 400))
    const reads = !gone && loaded !== null
    // A document takes the window; anything else gets a box its own size.
    const fitted = file.gone || !['pdf', 'csv', 'markdown', 'text'].includes(type)

    return (
        <Modal open fill={!fitted} sheet={fitted} label={`Preview of ${file.name}`} onClose={onClose}>
        <FilePreview
            look={fitted ? 'fitted' : 'dialog'}
            stage={reads ? 'document' : 'fit'}
            name={file.name}
            meta={[file.meta ?? (file.size > 0 ? fileSize(file.size) : null), note].filter(Boolean).join(' · ')}
            picture={type === 'image' && !gone ? { src: blobUrl ?? undefined, placeholder: thumbs.srcs[file.key], copyEdge: SCREEN_EDGE } : undefined}
            viewBar={
                type === 'csv' && reads ? (
                    <FilterTabs
                        aria-label="View"
                        value={view}
                        onChange={setView}
                        options={[{ value: 'table', label: 'Table' }, { value: 'raw', label: 'Text' }]}
                    />
                ) : undefined
            }
            details={details?.(index)}
            detailsOpen={detailsOpen}
            onDetailsOpenChange={setDetailsOpen}
            total={total}
            files={files.map((f, i) => ({
                name: f.name,
                current: i === index,
                onSelect: () => onIndex(i),
                ...(kind(f) === 'image' && !f.gone && { src: thumbs.srcs[f.key], onNear: () => thumbs.want(pictureOf(f)) }),
            }))}
            onPrevious={index > 0 ? () => onIndex(index - 1) : undefined}
            onNext={index < files.length - 1 ? () => onIndex(index + 1) : undefined}
            action={gone ? undefined : promote}
            onReply={
                gone || !reply
                    ? undefined
                    : () => {
                          onClose()
                          reply()
                      }
            }
            onDownload={gone ? undefined : () => void download()}
            onOpenInTab={gone ? undefined : () => void transport.openFile(url(file), file.name)}
            onClose={onClose}
        >
            {gone ? (
                <FilePreviewNote icon="alert" title="This file couldn’t be loaded" message="It may have been removed." />
            ) : type === 'audio' ? (
                <div className="w-[min(448px,var(--fit-w))]"><Audio key={file.key} src={transport.assetUrl(url(file))} path={url(file)} /></div>
            ) : type === 'video' ? (
                <video key={file.key} src={transport.assetUrl(url(file))} controls preload="metadata" aria-label={file.name} />
            ) : type === 'image' ? null : type === 'pdf' ? (
                blobUrl ? (
                    <iframe src={blobUrl} title={file.name} className="size-full rounded-sm border border-border bg-surface" />
                ) : (
                    <DotGrid label="Loading" />
                )
            ) : type === 'none' ? (
                <FilePreviewNote
                    title="No preview for this type"
                    message="Download it to open it in another app."
                    action={<Button variant="primary" icon="download" onClick={() => void download()}>Download</Button>}
                />
            ) : !loaded ? (
                <DotGrid label="Loading" />
            ) : type === 'csv' && view === 'table' ? (
                <Table
                    dense
                    label={file.name}
                    columns={header.map((label, i) => ({ label, sorted: sort?.col === i ? (sort.dir === 1 ? ('asc' as const) : ('desc' as const)) : undefined, onSort: () => setSort((s) => (s?.col === i ? (s.dir === 1 ? { col: i, dir: -1 } : null) : { col: i, dir: 1 })) }))}
                >
                    {body.map((r, i) => (
                        <TableRow key={i} cells={header.map((_, c) => r[c] ?? '')} />
                    ))}
                </Table>
            ) : type === 'markdown' ? (
                <Markdown size="document">{loaded.text}</Markdown>
            ) : (
                <pre className="whitespace-pre-wrap type-mono-sm text-fg">{loaded.text}</pre>
            )}
        </FilePreview>
        </Modal>
    )
}
