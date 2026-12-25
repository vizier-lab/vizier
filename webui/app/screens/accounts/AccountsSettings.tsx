import { AccountMark, AccountProblemTag, Button, Dialog, EntryList, EntryRow, MenuDivider, MenuItem, MoreMenu, TextField } from '@vizier/design'
import { useEffect, useState } from 'react'
import { transport, type Account } from '../../api/transport'
import { errorText } from '../../lib/desktop'
import { useAccounts } from '../../stores/accounts'
import { endRemote, remoteInUse } from '../../stores/ending'
import { useRemote } from '../../stores/remote'
import { toast } from '../../stores/toasts'
import { Section } from '../shared/Entries'
import { problemOf } from './menuAccounts'
import { accountIdentity } from './SignInAgain'

/** Short form of a fingerprint for a row: its first and last pairs. */
export const shortFingerprint = (sha256: string) => {
    const pairs = sha256.toUpperCase().split(':')
    return pairs.length > 6 ? `${pairs.slice(0, 3).join(':')}:…:${pairs.slice(-2).join(':')}` : sha256
}

function failed(title: string) {
    return (e: unknown) => toast.error(title, errorText(e, 'Something went wrong.'))
}

/** Settings › Desktop › Accounts: every account in menu order, with rename, sign out and remove. */
export function AccountsSection() {
    const { accounts, active, switchTo, openDialog } = useAccounts()
    const shell = transport.desktop!.accounts
    const [renaming, setRenaming] = useState<Account | null>(null)
    const [label, setLabel] = useState('')
    const [removing, setRemoving] = useState<Account | null>(null)
    const [doomed, setDoomed] = useState<string[]>([])
    useEffect(() => {
        setDoomed([])
        if (removing) void shell.apps(removing.id).then(setDoomed, () => {})
    }, [removing]) // eslint-disable-line react-hooks/exhaustive-deps
    const hasLocal = accounts.some((a) => a.kind === 'local')

    return (
        <Section
            title="Accounts"
            description="Switch between them from your avatar on the rail."
        >
            <EntryList aria-label="Accounts">
                {accounts.map((a) => {
                    const problem = problemOf(a)
                    return (
                        <EntryRow
                            key={a.id}
                            lead={<AccountMark kind={a.kind} label={a.label} size={28} />}
                            name={a.label}
                            detail={a.kind === 'server' ? <span className="type-mono-xs">{accountIdentity(a)}</span> : 'Runs on this machine'}
                            fact={a.id === active ? 'Active' : problem ? <AccountProblemTag problem={problem} /> : undefined}
                            action={
                                <MoreMenu label={`More for ${a.label}`} size="sm">
                                    {a.id !== active && <MenuItem label="Switch to it" onClick={() => void switchTo(a.id)} />}
                                    <MenuItem
                                        label="Rename…"
                                        onClick={() => {
                                            setLabel(a.label)
                                            setRenaming(a)
                                        }}
                                    />
                                    {a.kind === 'server' && a.status !== 'signed_out' && (
                                        <MenuItem
                                            label="Sign out"
                                            onClick={() =>
                                                void (async () => {
                                                    if (a.id === active && !(await endRemote({ kind: 'sign_out' }))) return
                                                    await shell.signOut(a.id)
                                                    if (a.id === active) location.replace('/')
                                                })().catch(failed('That account wasn’t signed out'))
                                            }
                                        />
                                    )}
                                    {a.kind === 'server' && a.status === 'signed_out' && (
                                        <MenuItem label="Sign in…" onClick={() => openDialog({ kind: 'sign_in', id: a.id })} />
                                    )}
                                    <MenuDivider />
                                    <MenuItem tone="danger" label="Remove from this app" onClick={() => setRemoving(a)} />
                                </MoreMenu>
                            }
                        />
                    )
                })}
            </EntryList>
            <div className="flex flex-wrap gap-8 pt-12">
                <Button size="sm" icon="plus" onClick={() => openDialog({ kind: 'add' })}>
                    Add an account
                </Button>
                {!hasLocal && (
                    <Button
                        size="sm"
                        icon="monitor"
                        onClick={() =>
                            void (async () => {
                                if (!(await endRemote({ kind: 'add_account' }))) return
                                await shell.setupLocal()
                                location.replace('/')
                            })().catch(failed('This computer wasn’t set up'))
                        }
                    >
                        Set up This computer
                    </Button>
                )}
            </div>

            <Dialog
                open={!!renaming}
                title="Rename account"
                confirmLabel="Rename"
                confirmDisabled={!label.trim() || label.trim().length > 64}
                onCancel={() => setRenaming(null)}
                onConfirm={() => {
                    const a = renaming!
                    setRenaming(null)
                    void shell.rename(a.id, label.trim()).catch(failed('That name wasn’t saved'))
                }}
            >
                <TextField label="Name" value={label} onChange={(e) => setLabel(e.target.value)} autoFocus helper="Shown in the account menu. Up to 64 characters." />
            </Dialog>
            <Dialog
                open={!!removing}
                tone="danger"
                title={removing ? `Remove ${removing.label}?` : ''}
                message={
                    (removing?.id === active && remoteInUse() ? `${remoteInUse()} Removing this account turns it off. ` : '') +
                    (removing?.kind === 'local'
                        ? 'This app stops showing Vizier on this computer. Its workspace, agents and files stay on disk, and you can set it up again.'
                        : `This app forgets the account and its sign-in. Nothing on the server changes.${
                              doomed.length ? ` Its apps on this computer are deleted with their data: ${doomed.join(', ')}.` : ''
                          }`)
                }
                confirmLabel={doomed.length ? 'Remove account and apps' : 'Remove'}
                onCancel={() => setRemoving(null)}
                onConfirm={() => {
                    const a = removing!
                    setRemoving(null)
                    void (async () => {
                        if (a.id === active) await useRemote.getState().turnOffAll()
                        await shell.remove(a.id)
                        if (a.id === active) location.replace('/')
                    })().catch(failed('That account wasn’t removed'))
                }}
            />
        </Section>
    )
}

/** Settings › Desktop › Certificates: servers whose certificate was trusted, with Forget. */
export function CertificatesSection() {
    const shell = transport.desktop!.accounts
    const [pins, setPins] = useState<{ id: string; host: string; sha256: string }[] | null>(null)
    const load = () => void shell.certificates().then(setPins, () => setPins([]))
    useEffect(load, []) // eslint-disable-line react-hooks/exhaustive-deps

    if (!pins?.length) return null
    return (
        <Section title="Certificates" description="Servers whose certificate you chose to trust.">
            <EntryList aria-label="Certificates">
                {pins.map((p) => (
                    <EntryRow
                        key={p.id}
                        lead={<AccountMark kind="server" label={p.host} size={28} />}
                        name={p.host}
                        mono
                        detail={<span className="type-mono-xs">SHA-256 {shortFingerprint(p.sha256)}</span>}
                        action={
                            <Button size="sm" onClick={() => void shell.trustForget(p.id).then(load, failed('That certificate wasn’t forgotten'))}>
                                Forget
                            </Button>
                        }
                    />
                ))}
            </EntryList>
        </Section>
    )
}
