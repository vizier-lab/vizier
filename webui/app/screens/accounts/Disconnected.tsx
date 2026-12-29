import { AccountsMenuSection, Button } from '@vizier/design'
import { useState } from 'react'
import { transport, type Account } from '../../api/transport'
import { AuthFrame, AuthHeading, useAuthBusy } from '../../layouts/AuthFrame'
import { useMenuAccounts } from './menuAccounts'

const TITLES: Partial<Record<Account['status'], string>> = {
    incompatible: 'This server can’t be used with this app',
    certificate_changed: 'This server’s certificate changed',
    unavailable: 'Vizier on this computer isn’t running',
}

/** Runs the frame's rings, from inside it. */
function Rings({ on }: { on: boolean }) {
    useAuthBusy(on)
    return null
}

/**
 * The active account can't serve: its server is down (it reconnects by itself), runs an
 * incompatible version, or shows a different certificate. The accounts stay one click away.
 */
export function Disconnected({ account }: { account: Account }) {
    const menu = useMenuAccounts()
    const [checking, setChecking] = useState(false)
    const where = account.host ?? account.label
    const down = account.status === 'unreachable'

    const tryNow = async () => {
        setChecking(true)
        try {
            // Switching to the active account connects it again now.
            await transport.desktop?.accounts.switch(account.id)
        } catch {
            /* the status line says why */
        } finally {
            setChecking(false)
        }
    }

    return (
        <AuthFrame live={false} status={{ tone: 'failed', text: down ? `${where} unreachable` : where }}>
            <div className="flex flex-col gap-16">
                <AuthHeading title={down ? `Nothing from ${account.label} yet` : (TITLES[account.status] ?? `${account.label} can’t be opened`)}>
                    {down
                        ? `Vizier can’t reach ${where}. Trying again by itself.`
                        : account.status === 'certificate_changed'
                          ? `${account.reason ?? ''} If whoever runs it says the certificate changed, forget the old one in Settings › Desktop and sign in again.`
                          : account.reason}
                </AuthHeading>
                <Rings on={checking} />
                {down && (
                    <div className="flex justify-center">
                        <Button size="lg" loading={checking} onClick={tryNow}>
                            {checking ? 'Trying…' : 'Try now'}
                        </Button>
                    </div>
                )}
                {menu && (
                    <div role="menu" aria-label="Accounts" className="-mx-8 flex flex-col">
                        <span aria-hidden className="mx-8 mb-8 h-4 dotted-rule" />
                        <AccountsMenuSection accounts={menu} />
                    </div>
                )}
            </div>
        </AuthFrame>
    )
}
