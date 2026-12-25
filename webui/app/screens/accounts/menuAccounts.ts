import type { AccountProblem, UserMenuAccounts } from '@vizier/design'
import { useNavigate } from 'react-router'
import { transport, type Account } from '../../api/transport'
import { useAccounts } from '../../stores/accounts'
import { endRemote } from '../../stores/ending'
import { accountIdentity } from './SignInAgain'

/** What an account row says about an account that isn't simply ready. */
export function problemOf(a: Account): AccountProblem | undefined {
    return a.status === 'ready' || a.status === 'starting' ? undefined : a.status
}

/** The accounts as the account menu shows them, with its actions; null outside the desktop app. */
export function useMenuAccounts(): UserMenuAccounts | null {
    const { accounts, active, switchTo, openDialog } = useAccounts()
    const navigate = useNavigate()
    if (!transport.desktop || !active) return null
    const hasLocal = accounts.some((a) => a.kind === 'local')
    return {
        active,
        list: accounts.map((a) => ({
            id: a.id,
            kind: a.kind,
            label: a.label,
            sub: a.kind === 'server' ? accountIdentity(a) : undefined,
            problem: problemOf(a),
        })),
        onSwitch: (id) => void switchTo(id),
        onSetUpLocal: hasLocal
            ? undefined
            : () =>
                  void endRemote({ kind: 'add_account' }).then(
                      (yes) => (yes ? transport.desktop!.accounts.setupLocal().then(() => location.replace('/'), () => {}) : undefined),
                      () => {}
                  ),
        onAdd: () => openDialog({ kind: 'add' }),
        onManage: () => navigate('/settings/desktop'),
    }
}
