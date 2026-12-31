import { createContext, useContext } from 'react'
import type { SessionFileRecord } from '../../api/frames'
import type { Reference } from '../../lib/references'
import { sessionFileOf } from './filePromotion'

export type Referring = {
    /** The conversation's files: what a file here is called to its agent. */
    files: SessionFileRecord[]
    /** Puts it above the text in the message box. */
    refer: (reference: Reference) => void
}

/** Given by a conversation this person can write in; elsewhere nothing offers a reply. */
export const ReferringContext = createContext<Referring | null>(null)

/** What starts a message about a file; undefined where there is no message box, or the file is gone. */
export function useReplyAbout(): (file: { name: string; path?: string | null; gone?: boolean }) => (() => void) | undefined {
    const referring = useContext(ReferringContext)
    return ({ name, path, gone }) => {
        if (!referring || gone) return undefined
        // A second file of a name is kept as "name (2).ext", which is what the agent knows it by.
        const known = path ? sessionFileOf(referring.files, path)?.filename : undefined
        return () => referring.refer({ kind: 'file', name: known ?? name })
    }
}

export type ProjectReferences = {
    /** Shows it where it is: the file at its lines, the page, the folder, the command. */
    open: (reference: Reference) => void
    /** It is known not to be there any more. */
    gone: (reference: Reference) => boolean
}

/** Given by a project's workspace; elsewhere what a message says about a project leads nowhere. */
export const ProjectReferencesContext = createContext<ProjectReferences | null>(null)
