import { AccountsMenuSection, Button, Notice, ServerIdentity, TextField } from '@vizier/design'
import { useState, type FormEvent } from 'react'
import { transport, type Account } from '../../api/transport'
import { AuthFrame } from '../../layouts/AuthFrame'
import { errorText } from '../../lib/desktop'
import { useMenuAccounts } from './menuAccounts'

/** `sam@team.example.com`, the identity a server account signs in as. */
export const accountIdentity = (a: Pick<Account, 'username' | 'host'>) => (a.username && a.host ? `${a.username}@${a.host}` : (a.host ?? ''))

/**
 * Signs a signed-out server account back in with only its password: the username is the
 * account's own. Used in the sign-in-again dialog and as the page of an active signed-out account.
 */
export function SignInAgainForm({ account, onCancel, onSignedIn }: { account: Account; onCancel?: () => void; onSignedIn: () => void }) {
    const [password, setPassword] = useState('')
    const [busy, setBusy] = useState(false)
    const [error, setError] = useState<string | null>(null)

    const submit = async (e: FormEvent) => {
        e.preventDefault()
        if (!password) return
        setBusy(true)
        setError(null)
        try {
            await transport.desktop!.accounts.signIn(account.id, password)
            onSignedIn()
        } catch (err) {
            setError(errorText(err, 'Sign-in failed.'))
            setBusy(false)
        }
    }

    return (
        <form onSubmit={submit} className="flex flex-col gap-16">
            <ServerIdentity host={account.label} detail={accountIdentity(account)} />
            <p className="type-ui-para text-muted">Your session on this server ended. Sign in again to open it.</p>
            {error && <Notice tone="failed" title="Couldn’t sign you in">{error}</Notice>}
            <TextField
                label="Password"
                type="password"
                value={password}
                onChange={(e) => setPassword(e.target.value)}
                autoComplete="current-password"
                placeholder="Enter your password"
                invalid={error !== null}
                autoFocus
            />
            <div className="flex justify-end gap-8">
                {onCancel && <Button onClick={onCancel}>Cancel</Button>}
                <Button type="submit" variant="primary" loading={busy} disabled={!password}>
                    Sign in
                </Button>
            </div>
        </form>
    )
}

/** The whole window for an active account whose session ended. */
export function SignInAgainPage({ account }: { account: Account }) {
    const menu = useMenuAccounts()
    const others = menu && { ...menu, list: menu.list.filter((a) => a.id !== account.id) }
    return (
        <AuthFrame live={false} status={{ tone: 'off', text: `${account.label} · signed out` }}>
            <div className="flex flex-col gap-24">
                <div className="flex flex-col gap-6">
                    <h1 className="type-display text-fg">Sign in to {account.label}</h1>
                </div>
                <SignInAgainForm account={account} onSignedIn={() => location.reload()} />
                {others && (others.list.length > 0 || others.onSetUpLocal) && (
                    <div role="menu" aria-label="Accounts" className="flex flex-col rounded-lg border border-border p-6">
                        <AccountsMenuSection accounts={others} />
                    </div>
                )}
            </div>
        </AuthFrame>
    )
}
