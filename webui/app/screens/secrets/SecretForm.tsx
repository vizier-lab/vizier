import { Button, Notice, TextField } from '@vizier/design'
import { useState } from 'react'

const NAME_RULE = "1–128 characters: letters, digits, '.', '_' or '-'."
const VALUE_RULE = '8–65,536 bytes. You won’t be able to view it again.'
const NAME_PATTERN = /^[A-Za-z0-9._-]{1,128}$/
const MIN_VALUE_BYTES = 8
const MAX_VALUE_BYTES = 65_536

export const messageOf = (e: unknown, fallback: string) => (e instanceof Error && e.message ? e.message : fallback)

/** Bytes, not characters: the server counts the stored UTF-8 exactly. */
const byteLength = (value: string) => new TextEncoder().encode(value).length

type Props = {
    mode: 'create' | 'replace'
    /** Fixed in replace mode. */
    name?: string
    message?: string
    onCancel: () => void
    onSave: (name: string, value: string) => Promise<void>
}

/** The create and replace forms differ only in the name field and the sentence above it. */
export function SecretForm({ mode, name: fixedName, message, onCancel, onSave }: Props) {
    const [name, setName] = useState(fixedName ?? '')
    const [value, setValue] = useState('')
    const [busy, setBusy] = useState(false)
    const [problem, setProblem] = useState<string>()
    const [problemOn, setProblemOn] = useState<'name' | 'value'>('value')

    const nameOk = NAME_PATTERN.test(name)
    const valueOk = byteLength(value) >= MIN_VALUE_BYTES && byteLength(value) <= MAX_VALUE_BYTES
    const canSave = nameOk && valueOk && !busy

    const submit = async () => {
        setBusy(true)
        setProblem(undefined)
        try {
            // The value is sent exactly as typed: the server stores it without trimming.
            await onSave(mode === 'replace' ? (fixedName ?? name) : name, value)
        } catch (e) {
            const text = messageOf(e, 'The secret could not be saved.')
            setProblem(text)
            // The server states which rule failed; put that under the field it names.
            setProblemOn(text.toLowerCase().includes('name') ? 'name' : 'value')
        } finally {
            setBusy(false)
        }
    }

    return (
        <form
            className="flex flex-col gap-16"
            onSubmit={(e) => {
                e.preventDefault()
                // It may be open over another form, which React would hand this to as well.
                e.stopPropagation()
                if (canSave) void submit()
            }}
        >
            {message && <p className="type-small-para text-muted">{message}</p>}
            {problem && <Notice tone="failed" title="It wasn’t saved">{problem}</Notice>}
            <TextField
                label="Name"
                mono
                locked={mode === 'replace'}
                readOnly={mode === 'replace'}
                value={name}
                autoComplete="off"
                spellCheck={false}
                helper={problem && problemOn === 'name' ? problem : NAME_RULE}
                invalid={!!problem && problemOn === 'name'}
                autoFocus={mode === 'create'}
                onChange={(e) => setName(e.target.value)}
            />
            <TextField
                label="Value"
                type="password"
                autoComplete="off"
                spellCheck={false}
                value={value}
                helper={problem && problemOn === 'value' ? problem : VALUE_RULE}
                invalid={!!problem && problemOn === 'value'}
                autoFocus={mode === 'replace'}
                onChange={(e) => setValue(e.target.value)}
            />
            <div className="flex justify-end gap-10">
                <Button type="button" onClick={onCancel} disabled={busy}>
                    Cancel
                </Button>
                <Button type="submit" variant="primary" loading={busy} disabled={!canSave}>
                    {mode === 'create' ? 'Add secret' : 'Replace value'}
                </Button>
            </div>
        </form>
    )
}
