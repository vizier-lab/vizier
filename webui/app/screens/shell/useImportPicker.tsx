import { useRef } from 'react'
import { useNavigate } from 'react-router'
import { useCapabilities } from '../../stores/capabilities'
import { useSession } from '../../stores/session'
import { openImportFile } from './openImportFile'

/** The file window Import opens. `open` is absent for someone with nothing they may import. */
export function useImportPicker() {
    const navigate = useNavigate()
    const mayAgent = useSession((s) => s.can('agents:create'))
    const appsOn = useCapabilities((s) => s.apps)
    const picker = useRef<HTMLInputElement>(null)
    const input = (
        <input
            ref={picker}
            type="file"
            hidden
            aria-label="File to import"
            accept=".vz,.vzapp,.Vizierfile,Vizierfile"
            // So that choosing several is answered, not silently cut to the first.
            multiple
            onChange={(e) => {
                const files = [...(e.target.files ?? [])]
                e.target.value = ''
                if (files.length) void openImportFile(files, navigate)
            }}
        />
    )
    return {
        input,
        open: mayAgent || appsOn ? () => picker.current?.click() : undefined,
        label: appsOn ? 'Import agent or app' : 'Import agent',
    }
}
