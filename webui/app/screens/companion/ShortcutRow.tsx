import { Button, EntryRow, Kbd } from '@vizier/design'
import { useEffect, useState } from 'react'
import { transport, type CompanionShortcut } from '../../api/transport'
import { keysText, pressedShortcut } from '../../lib/companion'
import { errorText } from '../../lib/desktop'

/** The shortcut that opens the island from any program: what it is, and a new one by pressing it. */
export function ShortcutRow() {
    const companion = transport.desktop?.companion
    const [shortcut, setShortcut] = useState<CompanionShortcut>()
    const [recording, setRecording] = useState(false)
    const [problem, setProblem] = useState<string>()

    useEffect(() => void companion?.shortcut().then(setShortcut, () => {}), [companion])

    useEffect(() => {
        if (!recording || !companion) return
        const press = (e: KeyboardEvent) => {
            e.preventDefault()
            e.stopPropagation()
            if (e.key === 'Escape') return setRecording(false)
            const keys = pressedShortcut(e)
            if (!keys) return
            setRecording(false)
            setProblem(undefined)
            companion.setShortcut(keys).then(setShortcut, (err) => setProblem(errorText(err, 'That shortcut can’t be used.')))
        }
        const stop = () => setRecording(false)
        window.addEventListener('keydown', press, true)
        window.addEventListener('pointerdown', stop, true)
        window.addEventListener('blur', stop)
        return () => {
            window.removeEventListener('keydown', press, true)
            window.removeEventListener('pointerdown', stop, true)
            window.removeEventListener('blur', stop)
        }
    }, [recording, companion])

    if (!companion || !shortcut) return null
    const reason = problem ?? (shortcut.working ? undefined : (shortcut.reason ?? undefined))
    return (
        <>
            <EntryRow
                name="Shortcut"
                detail={shortcut.by_system ? 'From any app. Your system’s keyboard settings decide the keys.' : 'From any app'}
                action={
                    <div className="flex items-center gap-12">
                        {recording ? (
                            <span role="status" className="type-ui text-muted">
                                Press the new keys, or Esc
                            </span>
                        ) : (
                            <Kbd>{keysText(shortcut.keys)}</Kbd>
                        )}
                        {!shortcut.by_system && !recording && (
                            <Button size="sm" onClick={() => setRecording(true)}>
                                Change
                            </Button>
                        )}
                    </div>
                }
            />
            {reason && (
                <p role="alert" className="pt-8 type-small text-failed-text">
                    {reason}. {!shortcut.working && 'Choose a different shortcut; the tray icon works meanwhile.'}
                </p>
            )}
        </>
    )
}
