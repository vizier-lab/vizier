import { Button, Notice, SetupChoice, TextField } from '@vizier/design'
import { useEffect, useState, type FormEvent } from 'react'
import { formatApiVersion, transport } from '../../api/transport'
import { AuthFrame, type AuthStatus } from '../../layouts/AuthFrame'
import { errorText } from '../../lib/desktop'
import { useAccounts } from '../../stores/accounts'
import { ServerSteps, type ServerAnswer } from '../accounts/ServerSteps'

/** The same minimum as the Settings › Password form. */
const MIN_PASSWORD = 8

type Where = 'this_computer' | 'server'

function Owner({ onBack }: { onBack: () => void }) {
    const shell = transport.desktop!
    const [username, setUsername] = useState('')
    const [password, setPassword] = useState('')
    const [busy, setBusy] = useState(false)
    const [error, setError] = useState<string>()
    const valid = !!username.trim() && password.length >= MIN_PASSWORD

    const submit = async (e: FormEvent) => {
        e.preventDefault()
        if (!valid) return
        setBusy(true)
        setError(undefined)
        try {
            // The workspace is made only now, so Back before this leaves nothing behind.
            await shell.accounts.setupLocal()
            const state = await shell.state()
            if (state.state === 'needs_owner') await shell.setupOwner(username.trim(), password)
            // Anything else (an existing workspace, one in use, a failure) is the bootstrap's to show.
            useAccounts.getState().endFirstRun()
        } catch (err) {
            setError(errorText(err, 'The owner could not be created.'))
            setBusy(false)
        }
    }

    return (
        <form className="flex flex-col gap-16" onSubmit={submit}>
            <div>
                <Button variant="ghost" size="sm" icon="chevron-left" onClick={onBack}>
                    Back
                </Button>
            </div>
            <div className="flex flex-col gap-6">
                <h1 className="type-display text-fg">Make yourself the owner</h1>
                <p className="type-ui-para text-muted">The owner of the Vizier on this computer. The password also protects opening it from a browser.</p>
            </div>
            {error && <Notice tone="failed" title="The owner wasn’t created">{error}</Notice>}
            <TextField label="Name" size="lg" autoComplete="username" value={username} onChange={(e) => setUsername(e.target.value)} autoFocus />
            <TextField
                label="Password"
                size="lg"
                type="password"
                autoComplete="new-password"
                placeholder={`At least ${MIN_PASSWORD} characters`}
                value={password}
                invalid={password !== '' && password.length < MIN_PASSWORD}
                helper={password !== '' && password.length < MIN_PASSWORD ? `At least ${MIN_PASSWORD} characters.` : undefined}
                onChange={(e) => setPassword(e.target.value)}
            />
            <Button type="submit" variant="primary" size="lg" block loading={busy} disabled={!valid}>
                Continue
            </Button>
        </form>
    )
}

/** A fresh install: where the agents run, then the owner here or a sign-in there. */
export function FirstRun() {
    const [where, setWhere] = useState<Where | null>(null)
    const [version, setVersion] = useState<string>()
    const [server, setServer] = useState<{ answer: ServerAnswer | null; unreachable: boolean; host: string }>({ answer: null, unreachable: false, host: '' })

    useEffect(() => {
        transport.desktop!.appVersion().then(setVersion, () => {})
    }, [])

    const app = `Vizier app${version ? ` ${version}` : ''}`
    let status: AuthStatus = { tone: 'off', text: app }
    if (where === 'this_computer') status = { tone: 'off', text: `This computer · ${app}` }
    if (where === 'server' && server.unreachable) status = { tone: 'failed', text: `${server.host} unreachable` }
    if (where === 'server' && server.answer) {
        const a = server.answer
        const runs = a.version ? ` · v${a.version} · API ${formatApiVersion(a.api_version)}` : ''
        status = { tone: 'live', text: `Server online · ${server.host}${runs}` }
    }

    return (
        <AuthFrame live={where === 'server' && !!server.answer} status={status}>
            {where === null && (
                <div className="flex flex-col gap-16">
                    <div className="flex flex-col gap-6">
                        <h1 className="type-display text-fg">Welcome to Vizier</h1>
                        <p className="type-ui-para text-muted">Where should your agents run?</p>
                    </div>
                    <SetupChoice<Where>
                        label="Where should your agents run?"
                        onChoose={setWhere}
                        options={[
                            {
                                key: 'this_computer',
                                icon: 'monitor',
                                title: 'On this computer',
                                description: 'Vizier runs inside this app. Your agents, memory and files stay on this machine.',
                            },
                            {
                                key: 'server',
                                icon: 'server',
                                title: 'On a server',
                                description: 'Sign in to a Vizier that you, your team or your household already runs.',
                            },
                        ]}
                    />
                    <p className="type-small text-faint">You can add the other later from your avatar on the rail.</p>
                </div>
            )}
            {where === 'this_computer' && <Owner onBack={() => setWhere(null)} />}
            {where === 'server' && (
                <ServerSteps
                    onBack={() => {
                        setServer({ answer: null, unreachable: false, host: '' })
                        setWhere(null)
                    }}
                    onAnswer={(answer, refusal, host) => setServer({ answer, unreachable: refusal?.code === 'unreachable', host })}
                />
            )}
        </AuthFrame>
    )
}
