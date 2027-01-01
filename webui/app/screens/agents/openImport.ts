import { useImport } from '../../lib/importDraft'
import { useSession } from '../../stores/session'
import { toast } from '../../stores/toasts'

export const IMPORT_PATH = '/agents/import'

/**
 * Opens the import page for a file, from the rail's Import, the search, or a file opened with the
 * desktop app. The page opens at once and shows the file being sent and checked. A file already
 * read there is only replaced once the person says so.
 */
export function openImport(file: File, navigate: (href: string) => void): void {
    if (!useSession.getState().can('agents:create')) {
        toast.error('That file can’t be imported', 'Your role can’t create agents. Nothing was changed.')
        return
    }
    // Read, and perhaps partly set up: the page that holds it asks first.
    if (useImport.getState().held.stage === 'ready') {
        useImport.setState({ pending: file })
        return
    }
    void useImport.getState().open(file)
    navigate(IMPORT_PATH)
}
