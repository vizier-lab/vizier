import { useEffect, useState } from 'react'
import { Dialog, Icon, IconButton, TextField } from '@vizier/design'
import type { SensitiveAsk } from '../../api/frames'

export type { SensitiveAsk } from '../../api/frames'

/**
 * The masked dialog for one sensitive value.
 *
 * The field starts masked, reveals only on an explicit press, never autocompletes and never
 * offers itself to a password manager. Every way of closing it (Dismiss, Escape, an outside press,
 * the close control) arrives as the dialog's cancel and declines the ask, so the script is never
 * left waiting.
 *
 * The value is not kept after submit: the dialog reports it once and unmounts.
 */
export function SensitiveAskDialog({
    ask,
    agentName,
    onAnswer,
    onClosed,
}: {
    ask: SensitiveAsk | null
    /** Who is asking, named above the field. */
    agentName?: string
    onAnswer: (askId: string, value: string | null) => void
    onClosed?: () => void
}) {
    const [value, setValue] = useState('')
    const [revealed, setRevealed] = useState(false)
    const [error, setError] = useState<string | null>(null)

    useEffect(() => {
        // A new ask starts empty, masked, and focused: the person's next keypress is the value.
        setValue('')
        setRevealed(false)
        setError(null)
        document.getElementById('sensitive-ask-value')?.focus()
    }, [ask?.ask_id])

    if (!ask) return null
    const current = ask

    const tooShort = value.length > 0 && value.length < current.min_bytes
    const tooLong = value.length > current.max_bytes

    function submit() {
        if (value.trim().length === 0) {
            setError('Type a value to send, or dismiss.')
            return
        }
        if (tooLong) {
            setError(`That's ${value.length} characters; the most it takes is ${current.max_bytes}.`)
            return
        }
        // Never trimmed: the value is what the person typed.
        onAnswer(current.ask_id, value)
        // And not kept: the field is empty before the dialog has even closed.
        setValue('')
        setRevealed(false)
    }

    const decline = () => {
        onAnswer(current.ask_id, null)
        onClosed?.()
    }

    // A value under the floor can't be scrubbed from the run's report; said before it is sent.
    const short = tooShort
        ? `That's shorter than ${current.min_bytes} characters, so it can't be hidden from the run's report.`
        : !current.protected
          ? `A value shorter than ${current.min_bytes} characters can't be hidden from the run's report.`
          : null

    return (
        <Dialog
            open
            title={current.label ?? 'A value is needed'}
            onCancel={decline}
            confirmLabel="Send"
            cancelLabel="Dismiss"
            onConfirm={submit}
        >
            <div className="flex flex-col gap-12">
                <p className="type-ui-para text-muted">
                    {agentName ? `${agentName} asks: ` : ''}
                    {current.purpose}
                </p>

                <TextField
                    label="Value"
                    type={revealed ? 'text' : 'password'}
                    id="sensitive-ask-value"
                    value={value}
                    autoComplete="off"
                    data-1p-ignore
                    data-lpignore="true"
                    onChange={(event) => {
                        setValue(event.target.value)
                        setError(null)
                    }}
                    onKeyDown={(event) => event.key === 'Enter' && submit()}
                    aria-describedby={`${current.ask_id}-help`}
                    // The reveal lives inside the field, as an eye: the value stays masked until it is pressed.
                    suffix={
                        <IconButton
                            variant="ghost"
                            size="sm"
                            icon={revealed ? 'eye-closed' : 'eye'}
                            aria-label={revealed ? 'Hide value' : 'Show value'}
                            onClick={() => setRevealed((shown) => !shown)}
                        />
                    }
                />

                {short && (
                    <p className="flex items-start gap-8 type-small-para text-retrying" role="alert">
                        <Icon name="alert" size={13} className="mt-2 shrink-0" />
                        {short}
                    </p>
                )}
                {error && (
                    <p className="flex items-start gap-8 type-small-para text-failed-text" role="alert">
                        <Icon name="alert" size={13} className="mt-2 shrink-0" />
                        {error}
                    </p>
                )}

                <p id={`${current.ask_id}-help`} className="flex items-start gap-8 type-small-para text-faint">
                    <Icon name="lock" size={13} className="mt-2 shrink-0" />
                    The value goes to this run only. It is never written to the conversation.
                </p>
            </div>
        </Dialog>
    )
}
