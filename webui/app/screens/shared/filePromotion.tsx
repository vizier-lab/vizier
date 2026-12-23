import { Button } from '@vizier/design'
import { createContext, useContext, useState } from 'react'
import type { SessionFileRecord } from '../../api/frames'
import type { PreviewFile } from './FilePreviewModal'

export type FilePromotion = {
    /** The conversation's own files: what can be promoted. */
    files: SessionFileRecord[]
    /** Resolves to whether the file is an artifact now. */
    promote: (file: SessionFileRecord) => Promise<boolean>
}

/** Given by a conversation whose files this person may keep as artifacts; elsewhere no preview offers it. */
export const PromotionContext = createContext<FilePromotion | null>(null)

/** The conversation's record of a previewed file. An artifact is kept elsewhere and has none. */
export const sessionFileOf = (files: SessionFileRecord[], url: string) =>
    files.find((f) => url.split('?')[0].endsWith(`/files/${f.file_id}`))

/** Promote, in the header of a preview; nothing for a file that isn't the conversation's. */
export function usePromoteAction(file: PreviewFile) {
    const promotion = useContext(PromotionContext)
    const [states, setStates] = useState<Record<string, 'busy' | 'done' | undefined>>({})
    const record = promotion && !file.gone ? sessionFileOf(promotion.files, file.url) : undefined
    if (!promotion || !record) return undefined
    const state = states[record.id]
    const set = (next: 'done' | 'busy' | undefined) => setStates((all) => ({ ...all, [record.id]: next }))
    return (
        <Button
            loading={state === 'busy'}
            disabled={state === 'done'}
            title="Keep it as one of the agent’s artifacts"
            className="max-lg:h-44"
            onClick={() => {
                set('busy')
                void promotion.promote(record).then((ok) => set(ok ? 'done' : undefined))
            }}
        >
            {state === 'done' ? 'Promoted' : 'Promote'}
        </Button>
    )
}
