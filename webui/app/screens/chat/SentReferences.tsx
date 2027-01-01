import { ReferenceLine } from '@vizier/design'
import { useContext, useState } from 'react'
import type { SessionFileRecord } from '../../api/frames'
import { referenceLabel, referenceSource, type Reference } from '../../lib/references'
import { ProjectReferencesContext } from '../shared/references'
import { FilePreviewDialog } from './FilePreviewDialog'

/** What a sent message was about: a quote leads to where it was said, a file opens, and what is of a project opens in it. */
export function SentReferences({ references, files, onShow }: { references: Reference[]; files: SessionFileRecord[]; onShow?: (uid: string) => void }) {
    const [open, setOpen] = useState<SessionFileRecord | null>(null)
    const project = useContext(ProjectReferencesContext)
    const go = (r: Reference): (() => void) | undefined => {
        if (r.kind === 'quote') return r.uid && onShow ? () => onShow(r.uid!) : undefined
        if (r.kind === 'file') {
            const file = files.find((f) => f.filename === r.name)
            return file && (() => setOpen(file))
        }
        return project && !project.gone(r) ? () => project.open(r) : undefined
    }
    return (
        <>
            {references.map((r, i) => (
                <ReferenceLine key={i} kind={r.kind} source={referenceSource(r)} label={referenceLabel(r)} onOpen={go(r)} />
            ))}
            {open && <FilePreviewDialog files={[open]} index={0} onIndex={() => {}} onClose={() => setOpen(null)} />}
        </>
    )
}
