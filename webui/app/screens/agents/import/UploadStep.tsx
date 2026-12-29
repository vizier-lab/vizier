import { Button, FileProgress, SettingsSection } from '@vizier/design'
import { useRef } from 'react'
import { useMobile } from '../../../lib/useMobile'
import { bytes } from '../../../lib/format'
import type { HeldImport } from '../../../lib/importDraft'

/** The file on its way: sent, then checked, or why it can't be imported. */
export function UploadStep({ held, onFile }: { held: HeldImport; onFile: (file: File) => void }) {
    const phone = useMobile()
    const picker = useRef<HTMLInputElement>(null)
    const pick = (label: string) => <Button onClick={() => picker.current?.click()}>{label}</Button>
    return (
        <SettingsSection title="File" description="Nothing is saved until you create the agent.">
            {held.stage === 'none' ? (
                <>
                    <p className="type-ui-para text-muted">{phone ? 'A .vz file or a Vizierfile, exported from Vizier.' : 'Drop a .vz file or a Vizierfile here, or choose one.'}</p>
                    <div>{pick('Choose a file')}</div>
                </>
            ) : (
                <FileProgress
                    name={held.file.name}
                    state={held.stage}
                    value={held.stage === 'sending' && held.sent !== undefined ? Math.min(100, Math.round(held.sent * 100)) : undefined}
                    amount={held.stage !== 'sending' ? undefined : held.sent === undefined ? `Sending ${bytes(held.file.size)}` : `${bytes(held.sent * held.file.size)} of ${bytes(held.file.size)}`}
                    reason={held.stage === 'failed' ? `${held.reason} Nothing was changed.` : undefined}
                >
                    {held.stage === 'failed' ? (
                        <>
                            {pick('Choose another file')}
                            <Button onClick={() => onFile(held.file)}>Try again</Button>
                        </>
                    ) : held.stage === 'ready' ? (
                        pick('Choose another file')
                    ) : undefined}
                </FileProgress>
            )}
            <input
                ref={picker}
                type="file"
                hidden
                aria-label="File to import"
                accept=".vz,.Vizierfile,Vizierfile"
                onChange={(e) => {
                    const file = e.target.files?.[0]
                    e.target.value = ''
                    if (file) onFile(file)
                }}
            />
        </SettingsSection>
    )
}
