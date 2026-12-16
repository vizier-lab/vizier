import { Button, Notice, TextField } from '@vizier/design'
import { useState } from 'react'
import { changePassword } from '../../api/endpoints/auth'
import { transport } from '../../api/transport'
import { useSession } from '../../stores/session'
import { toast } from '../../stores/toasts'
import { Section } from '../shared/Entries'

const MIN = 8

/** Settings › Profile: the password you sign in with. Its fields stay closed until asked for. */
export function PasswordSection() {
    const [open, setOpen] = useState(false)
    const [current, setCurrent] = useState('')
    const [next, setNext] = useState('')
    const [confirm, setConfirm] = useState('')
    const [busy, setBusy] = useState(false)
    const [error, setError] = useState<string>()
    // The desktop window is the workspace owner: it sets a new password without the current one,
    // which is also how a forgotten password is replaced. A browser still has to give it.
    const noCurrent = transport.authMode === 'desktop'

    const short = next !== '' && next.length < MIN
    const mismatch = confirm !== '' && confirm !== next
    const close = () => {
        setOpen(false)
        setCurrent('')
        setNext('')
        setConfirm('')
        setError(undefined)
    }

    const ready = (noCurrent || current !== '') && next.length >= MIN && confirm === next

    if (!open)
        return (
            <Section title="Password">
                <Button className="self-start" onClick={() => setOpen(true)}>
                    Change password
                </Button>
            </Section>
        )
    return (
        <Section title="Password">
            <form
                className="flex flex-col gap-16"
                onSubmit={async (e) => {
                    e.preventDefault()
                    if (!ready) return
                    setBusy(true)
                    setError(undefined)
                    try {
                        await changePassword(current, next)
                        if (noCurrent) await useSession.getState().load()
                        close()
                        toast.success('Password changed')
                    } catch (err) {
                        setError(err instanceof Error ? err.message : 'The password could not be changed.')
                    } finally {
                        setBusy(false)
                    }
                }}
            >
                {error && <Notice tone="failed" title="The password wasn’t changed">{error}</Notice>}
                {!noCurrent && (
                    <TextField label="Current password" type="password" autoComplete="current-password" autoFocus value={current} onChange={(e) => setCurrent(e.target.value)} />
                )}
                <TextField label="New password" type="password" autoComplete="new-password" autoFocus={noCurrent} value={next} invalid={short} helper={`At least ${MIN} characters.`} onChange={(e) => setNext(e.target.value)} />
                <TextField label="Confirm new password" type="password" autoComplete="new-password" value={confirm} invalid={mismatch} helper={mismatch ? 'Passwords do not match.' : undefined} onChange={(e) => setConfirm(e.target.value)} />
                <div className="flex gap-8">
                    <Button type="submit" variant="primary" loading={busy} disabled={!ready}>
                        Change password
                    </Button>
                    <Button type="button" disabled={busy} onClick={close}>
                        Cancel
                    </Button>
                </div>
            </form>
        </Section>
    )
}
