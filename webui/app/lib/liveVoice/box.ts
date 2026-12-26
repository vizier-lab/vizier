import type { VizierAttachment } from '../../api/frames'
import { draftFiles, draftReferences, useDrafts } from '../../stores/chatDrafts'
import type { MessageParts } from '../messageExtras'
import type { Reference } from '../references'

type Taken = { id: string; files: number[]; references: Reference[] }

/**
 * The files and references waiting in the message box while a call runs. A sentence takes them
 * along, and they leave the box once the server says that it carried them: until then a sentence
 * may still turn out to be a cough.
 */
export class CallBox {
    /** What sentences still on their way have with them, oldest first. */
    private taken: Taken[] = []

    /** What the sentence ending now takes along: nothing another one already has. */
    take(id: string, key: string | undefined): Pick<MessageParts, 'attachments' | 'references'> {
        if (!key) return {}
        const { files, references } = useDrafts.getState()
        // A file still uploading stays for a later sentence, so it never holds this one up.
        const ready = draftFiles(files, key).filter((f) => f.attachment && !this.taken.some((t) => t.files.includes(f.id)))
        const about = draftReferences(references, key).filter((r) => !this.taken.some((t) => t.references.includes(r)))
        this.taken.push({ id, files: ready.map((f) => f.id), references: about })
        return { attachments: ready.map((f) => f.attachment as VizierAttachment), references: about }
    }

    /** The server has answered for a sentence. */
    settle(id: string, carried: boolean, key: string | undefined) {
        const at = this.taken.findIndex((t) => t.id === id)
        if (at < 0) return
        const mine = this.taken[at]
        // Sentences are answered in order: an older one without an answer will not get one.
        this.taken = this.taken.slice(at + 1)
        if (!carried || !key) return
        const drafts = useDrafts.getState()
        for (const f of draftFiles(drafts.files, key)) if (mine.files.includes(f.id) && f.picture) URL.revokeObjectURL(f.picture)
        if (mine.files.length) drafts.setFiles(key, (all) => all.filter((f) => !mine.files.includes(f.id)))
        if (mine.references.length) drafts.setReferences(key, draftReferences(drafts.references, key).filter((r) => !mine.references.includes(r)))
    }

    /** A new call: nothing is on its way. */
    reset() {
        this.taken = []
    }
}
