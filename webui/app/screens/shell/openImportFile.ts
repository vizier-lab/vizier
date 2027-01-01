import { importKind } from '../../lib/importKind'
import { IMPORT_APP_PATH, useAppImport } from '../../stores/appImport'
import { useCapabilities } from '../../stores/capabilities'
import { toast } from '../../stores/toasts'
import { openImport } from '../agents/openImport'

/**
 * Takes what the person chose, dropped or opened with the app, and sends it to the import that fits
 * what is in it.
 */
export async function openImportFile(files: File[], navigate: (href: string) => void): Promise<void> {
    if (files.length > 1) {
        toast.error('Choose one file', 'One agent or app file at a time. Nothing was changed.')
        return
    }
    const [file] = files
    if (!file) return
    // A file that can't be read at all is as good as neither.
    const kind = await importKind(file).catch(() => 'neither' as const)
    if (kind === 'agent') return openImport(file, navigate)
    if (kind === 'neither') {
        toast.error('That isn’t an agent or app file', 'Nothing was changed.')
        return
    }
    if (!useCapabilities.getState().apps) {
        toast.error('Apps are part of the desktop app', 'Nothing was changed.')
        return
    }
    useAppImport.getState().choose(file)
    navigate(IMPORT_APP_PATH)
}
