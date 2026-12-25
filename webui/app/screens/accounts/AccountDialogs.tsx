import { Dialog, DotLoader } from '@vizier/design'
import { activeAccount, useAccounts } from '../../stores/accounts'
import { EndRemoteDialog } from './EndRemoteDialog'
import { ServerSteps } from './ServerSteps'
import { SignInAgainForm } from './SignInAgain'

/**
 * The desktop app's account dialogs (add an account, sign in again) and the veil shown while
 * another account opens, and the question before remote mode ends. Rendered once at the root; the account menu and settings open them
 * through the accounts store.
 */
export function AccountDialogs() {
    const { dialog, openDialog, switching, switchTo } = useAccounts()
    const view = useAccounts()
    const close = () => openDialog(null)
    const current = activeAccount(view)
    const signingIn = dialog?.kind === 'sign_in' ? view.accounts.find((a) => a.id === dialog.id) : undefined
    const opening = switching ? view.accounts.find((a) => a.id === switching) : undefined

    return (
        <>
            <Dialog open={dialog?.kind === 'add'} title="Add an account" confirmLabel="" size="form" onConfirm={close} onCancel={close}>
                {dialog?.kind === 'add' && <ServerSteps compact stayOn={current?.label} onBack={close} />}
            </Dialog>
            <Dialog open={!!signingIn} title={signingIn ? `Sign in to ${signingIn.label}` : ''} confirmLabel="" size="form" onConfirm={close} onCancel={close}>
                {signingIn && (
                    <SignInAgainForm
                        account={signingIn}
                        onCancel={close}
                        onSignedIn={() => {
                            close()
                            // The active account reloads on itself; another one is opened now.
                            if (signingIn.id === view.active) location.reload()
                            else void switchTo(signingIn.id)
                        }}
                    />
                )}
            </Dialog>
            <EndRemoteDialog />
            {opening && (
                <div className="fixed inset-0 z-50 grid place-items-center bg-ground" role="status" aria-live="polite">
                    <div className="flex flex-col items-center gap-8">
                        <DotLoader />
                        <span className="type-ui text-muted">Opening {opening.label}…</span>
                    </div>
                </div>
            )}
        </>
    )
}
