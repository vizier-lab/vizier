import { ReferenceLine } from '@vizier/design'
import { useState } from 'react'
import type { SessionFileRecord } from '../../api/frames'
import { referenceLabel, type Reference } from '../../lib/references'
import { FilePreviewDialog } from './FilePreviewDialog'

/** What a sent message was about: a quote leads to where it was said, a file opens. */
export function SentReferences({ references, files, onShow }: { references: Reference[]; files: SessionFileRecord[]; onShow?: (uid: string) => void }) {
    const [open, setOpen] = useState<SessionFileRecord | null>(null)
    return (
        <>
            {references.map((r, i) => {
                const file = r.kind === 'file' ? files.find((f) => f.filename === r.name) : undefined
                const { uid } = r.kind === 'quote' ? r : {}
                return <ReferenceLine key={i} kind={r.kind} label={referenceLabel(r)} onOpen={file ? () => setOpen(file) : uid && onShow ? () => onShow(uid) : undefined} />
            })}
            {open && <FilePreviewDialog files={[open]} index={0} onIndex={() => {}} onClose={() => setOpen(null)} />}
        </>
    )
}
