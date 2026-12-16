import { Button } from '@vizier/design'
import { useState, type ReactNode } from 'react'

type Props = {
    submit: string
    ready: boolean
    onSave: () => Promise<void>
    onCancel?: () => void
    /** At the far end of the buttons: what removes the thing being changed. */
    end?: ReactNode
    /** The fields; given what went wrong with the last save, to show under the field it is about. */
    children: (problem?: string) => ReactNode
}

/** A short form inside an open row: its fields and one button. */
export function InlineForm({ submit, ready, onSave, onCancel, end, children }: Props) {
    const [busy, setBusy] = useState(false)
    const [problem, setProblem] = useState<string>()
    return (
        <form
            className="flex flex-col gap-14"
            onSubmit={async (e) => {
                e.preventDefault()
                if (!ready || busy) return
                setBusy(true)
                setProblem(undefined)
                try {
                    await onSave()
                } catch (err) {
                    setProblem(err instanceof Error && err.message ? err.message : 'It could not be saved.')
                } finally {
                    setBusy(false)
                }
            }}
        >
            {children(problem)}
            <div className="flex flex-wrap items-center gap-12">
                <Button type="submit" size="sm" variant="primary" loading={busy} disabled={!ready}>
                    {submit}
                </Button>
                {onCancel && (
                    <Button type="button" size="sm" variant="ghost" onClick={onCancel}>
                        Cancel
                    </Button>
                )}
                {end}
            </div>
        </form>
    )
}

/** "Delete connection": at the far end of an open row's buttons. */
export function RemoveLink({ children, onClick, className = 'ml-auto' }: { children: ReactNode; onClick: () => void; className?: string }) {
    return (
        <button type="button" onClick={onClick} className={`${className} rounded-xs type-small-medium text-failed-text underline-offset-2 hover:underline`}>
            {children}
        </button>
    )
}
