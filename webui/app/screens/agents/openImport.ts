import { inspectImport } from '../../api/endpoints/agentFile'
import { holdImport, unreadableReason } from '../../lib/importDraft'
import { useSession } from '../../stores/session'
import { toast } from '../../stores/toasts'

/**
 * Opens the import page for a file, from the rail's Import agent or a file opened with the desktop
 * app. The page opens only for a file that can be read; otherwise the person stays where they were.
 */
export async function openImport(file: File, navigate: (href: string) => void): Promise<void> {
    if (!useSession.getState().can('agents:create')) {
        toast.error('That file can’t be imported', 'Your role can’t create agents. Nothing was changed.')
        return
    }
    try {
        holdImport({ file, plan: await inspectImport(file) })
        navigate('/agents/new?import=1')
    } catch (e) {
        toast.error('That file can’t be imported', `${unreadableReason(e)} Nothing was changed.`)
    }
}
