import { AccountsMenuSection, Banner, Button, EmptyState } from '@vizier/design'
import { useState } from 'react'
import { transport, type Account } from '../../api/transport'
import { useMenuAccounts } from './menuAccounts'

const TITLES: Partial<Record<Account['status'], string>> = {
    incompatible: 'This server can’t be used with this app',
    certificate_changed: 'This server’s certificate changed',
    unavailable: 'Vizier on this computer isn’t running',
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

    return (
        <div className="flex min-h-dvh flex-col bg-ground text-fg">
            {down && (
                <Banner
                    tone="offline"
                    title={`Vizier can’t reach ${where}`}
                    message="Trying again by itself. Your other accounts still work."
                />
            )}
            <main className="flex flex-1 items-center justify-center p-24">
                <div className="flex w-full max-w-sm flex-col gap-24">
                    <EmptyState
                        kind={down ? 'empty' : 'error'}
                        icon={down ? 'refresh' : undefined}
                        title={down ? `Nothing from ${account.label} yet` : (TITLES[account.status] ?? `${account.label} can’t be opened`)}
                        message={
                            account.status === 'certificate_changed'
                                ? `${account.reason ?? ''} If whoever runs it says the certificate changed, forget the old one in Settings › Desktop and sign in again.`
                                : (account.reason ?? undefined)
                        }
                        action={
                            down ? (
                                <Button
                                    loading={checking}
                                    onClick={async () => {
                                        setChecking(true)
                                        try {
                                            // Switching to the active account connects it again now.
                                            await transport.desktop?.accounts.switch(account.id)
                                        } catch {
                                            /* the status line says why */
                                        } finally {
                                            setChecking(false)
                                        }
                                    }}
                                >
                                    Try now
                                </Button>
                            ) : undefined
                        }
                    />
                    {menu && (
                        <div role="menu" aria-label="Accounts" className="flex flex-col rounded-lg border border-border p-6">
                            <AccountsMenuSection accounts={menu} />
                        </div>
                    )}
                </div>
            </main>
        </div>
    )
}
