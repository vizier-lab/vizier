import {
    Delivery,
    DeliveryBundle,
    DeliveryDocument,
    DeliveryFooter,
    DeliveryPictures,
    DeliveryRow,
    DeliveryVideo,
    fileExtension,
} from '@vizier/design'
import { useState } from 'react'
import { downloadFile } from '../../lib/download'
import { usePictures } from '../../lib/pictures'
import { fileSize } from '../../lib/upload'
import { FilePreviewModal, type PreviewFile } from '../shared/FilePreviewModal'
import { kindOf, mimeOf, usePreview, type StripFile } from '../shared/FileStrip'
import { Audio } from '../shared/Players'
import { Settle } from '../../lib/motion'
import { useReplyAbout } from '../shared/references'

const EXT = (name: string) => name.split('.').pop()?.toLowerCase() ?? ''
const AUDIO = new Set(['mp3', 'wav', 'ogg', 'oga', 'm4a', 'webm', 'opus', 'flac'])
const VIDEO = new Set(['mp4', 'mov', 'mkv', 'm4v'])

/** A file a message carries, wherever it is kept. `src` is an address a player or `<img>` loads as it is. */
export type DeliveredFile = StripFile & { src?: string | null }

type Media = 'picture' | 'video' | 'audio' | 'document'

function mediaOf(f: DeliveredFile): Media {
    const ext = EXT(f.name)
    if (kindOf(f) === 'image') return 'picture'
    if (VIDEO.has(ext) || f.mimeType?.startsWith('video/')) return 'video'
    if (AUDIO.has(ext) || f.mimeType?.startsWith('audio/')) return 'audio'
    return 'document'
}

const metaOf = (f: DeliveredFile) => [fileExtension(f.name), f.size ? fileSize(f.size) : null].filter(Boolean).join(' · ')

function download(f: DeliveredFile) {
    if (f.path) return void downloadFile(f.path, f.name)
    if (f.src) window.open(f.src, '_blank', 'noopener')
}

function Document({ file, onOpen }: { file: DeliveredFile; onOpen?: () => void }) {
    const onReply = useReplyAbout()({ name: file.name, path: file.path, gone: file.failed })
    const { preview, loading } = usePreview(file, kindOf(file))
    return (
        <DeliveryDocument
            name={file.name}
            size={file.size ? fileSize(file.size) : undefined}
            preview={preview}
            loading={loading}
            failed={file.failed}
            onOpen={onOpen}
            onReply={onReply}
            onDownload={() => download(file)}
        />
    )
}

function Row({ file, onOpen }: { file: DeliveredFile; onOpen?: () => void }) {
    const onReply = useReplyAbout()({ name: file.name, path: file.path, gone: file.failed })
    const media = mediaOf(file)
    const kind = kindOf(file)
    const { preview, loading } = usePreview(file, kind, media === 'picture' || media === 'document')
    return (
        <DeliveryRow
            name={file.name}
            meta={metaOf(file)}
            thumb={media === 'video' ? { kind: 'video' } : preview}
            loading={loading}
            failed={file.failed}
            onOpen={onOpen}
            onReply={onReply}
            onDownload={() => download(file)}
        />
    )
}

function Recording({ file }: { file: DeliveredFile }) {
    const onReply = useReplyAbout()({ name: file.name, path: file.path, gone: file.failed })
    return (
        <Delivery>
            {file.src && <Audio src={file.src} path={file.path} bare />}
            <DeliveryFooter name={file.name} meta={metaOf(file)} onReply={onReply} onDownload={() => download(file)} />
        </Delivery>
    )
}

function Film({ file }: { file: DeliveredFile }) {
    const onReply = useReplyAbout()({ name: file.name, path: file.path, gone: file.failed })
    const [on, setOn] = useState(false)
    return (
        <DeliveryVideo
            name={file.name}
            meta={metaOf(file)}
            onPlay={() => setOn(true)}
            playing={on && file.src ? <video src={file.src} controls autoPlay className="max-h-360 w-full bg-surface" /> : undefined}
            onReply={onReply}
            onDownload={() => download(file)}
        />
    )
}

function Pictures({ files, onOpen }: { files: DeliveredFile[]; onOpen: (f: DeliveredFile) => void }) {
    const replyAbout = useReplyAbout()
    // Past four, the grid only counts them.
    const shown = usePictures(files.slice(0, 4), 'screen')
    return (
        <DeliveryPictures
            pictures={files.map((f, i) => ({ ...shown[i], name: f.name }))}
            meta={files.length === 1 ? metaOf(files[0]) : fileExtension(files[0].name)}
            onOpen={(i) => onOpen(files[i])}
            onReply={files.length === 1 ? replyAbout({ name: files[0].name, path: files[0].path, gone: files[0].failed }) : undefined}
            onDownload={() => files.forEach(download)}
        />
    )
}

/**
 * The files of a message, a person's or the agent's, lifted off the page: one file as itself, two or more
 * pictures as one grid, anything else as one bundle with a row each. A press opens the preview,
 * which browses every file here it can show.
 */
export function Deliveries({ files }: { files: DeliveredFile[] }) {
    const [open, setOpen] = useState<number | null>(null)
    if (files.length === 0) return null
    const previews: PreviewFile[] = files
        .filter((f) => !f.failed && f.path)
        .map((f) => ({ key: f.key, name: f.name, mimeType: mimeOf(f), size: f.size ?? 0, url: f.path! }))
    const opener = (f: DeliveredFile) => {
        const at = previews.findIndex((p) => p.key === f.key)
        return at >= 0 ? () => setOpen(at) : undefined
    }
    const pictures = files.every((f) => mediaOf(f) === 'picture')

    let body
    if (pictures)
        body = <Pictures files={files} onOpen={(f) => opener(f)?.()} />
    else if (files.length === 1) {
        const f = files[0]
        const media = mediaOf(f)
        body =
            media === 'audio' ? <Recording file={f} /> : media === 'video' ? <Film file={f} /> : <Document file={f} onOpen={kindOf(f) === 'none' ? undefined : opener(f)} />
    } else
        body = (
            <DeliveryBundle label={`${files.length} files`} onDownloadAll={() => files.filter((f) => !f.failed).forEach(download)}>
                {files.map((f) => (
                    <Row key={f.key} file={f} onOpen={opener(f)} />
                ))}
            </DeliveryBundle>
        )

    return (
        <>
            <Settle>{body}</Settle>
            {open !== null && previews[open] && <FilePreviewModal files={previews} index={open} onIndex={setOpen} onClose={() => setOpen(null)} />}
        </>
    )
}
