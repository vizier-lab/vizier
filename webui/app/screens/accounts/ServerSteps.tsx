import { Button, CertificateDetails, Notice, ServerIdentity, TextField } from '@vizier/design'
import { useState, type FormEvent, type ReactNode } from 'react'
import { formatApiVersion, transport, type Certificate, type Probe } from '../../api/transport'
import { errorText } from '../../lib/desktop'
import { endRemote } from '../../stores/ending'

export type ServerAnswer = Extract<Probe, { ok: true }>
type Refusal = Extract<Probe, { ok: false }>

/** `team.example.com`, `home.lan:9999`: an address as people say it. */
export const hostOf = (address: string) => address.trim().replace(/^[a-z]+:\/\//i, '').replace(/\/.*$/, '')

/** "Vizier 0.35 · API 1.0", the line under a server's name. */
export const runsLine = (a: ServerAnswer) => `Vizier ${a.version} · API ${formatApiVersion(a.api_version)}`

type Step =
    | { at: 'address' }
    | { at: 'http'; answer: ServerAnswer; trust?: string }
    | { at: 'certificate'; certificate: Certificate; previous?: string }
    | { at: 'sign_in'; answer: ServerAnswer; trust?: string }

export type ServerStepsProps = {
    /** Leaves the first step: back to the first-run choice, or closes the dialog. */
    onBack: () => void
    /** What the address answered, or null while there is no answer; the frame words it. */
    onAnswer?: (answer: ServerAnswer | null, refusal: Refusal | null, host: string) => void
    /** After the account is added and active. The window reloads by default. */
    onDone?: () => void
    /** Inside a dialog with its own title: smaller step headings. */
    compact?: boolean
    /** The account the person stays on until sign-in succeeds, named under the address. */
    stayOn?: string
}

function Header({ title, compact, children }: { title: string; compact?: boolean; children?: ReactNode }) {
    const Heading = compact ? 'h3' : 'h1'
    return (
        <div className="flex flex-col gap-6">
            <Heading className={compact ? 'type-heading text-fg' : 'type-display text-fg'}>{title}</Heading>
            {children && <p className="type-ui-para text-muted">{children}</p>}
        </div>
    )
}

function BackLink({ onClick }: { onClick: () => void }) {
    return (
        <div>
            <Button variant="ghost" size="sm" icon="chevron-left" onClick={onClick}>
                Back
            </Button>
        </div>
    )
}

/** Adds a server account: its address, a plain-HTTP or certificate question when there is one, then sign-in. */
export function ServerSteps({ onBack, onAnswer, onDone = () => location.replace('/'), compact, stayOn }: ServerStepsProps) {
    const accounts = transport.desktop!.accounts
    const [step, setStep] = useState<Step>({ at: 'address' })
    const [address, setAddress] = useState('')
    const [refusal, setRefusal] = useState<Refusal | null>(null)
    const [username, setUsername] = useState('')
    const [password, setPassword] = useState('')
    const [error, setError] = useState<string | null>(null)
    const [busy, setBusy] = useState(false)
    const host = hostOf(address)

    const answered = (answer: ServerAnswer | null, refused: Refusal | null) => onAnswer?.(answer, refused, host)

    const toAddress = () => {
        setStep({ at: 'address' })
        setError(null)
        answered(null, null)
    }

    const probe = async (trust?: string) => {
        const res = await accounts.probe(address.trim())
        if (res.ok) {
            setRefusal(null)
            answered(res, null)
            setStep(res.insecure_http ? { at: 'http', answer: res, trust } : { at: 'sign_in', answer: res, trust })
            return
        }
        answered(null, res)
        if ((res.code === 'certificate_untrusted' || res.code === 'certificate_changed') && res.certificate) {
            setRefusal(null)
            setStep({ at: 'certificate', certificate: res.certificate, previous: res.old_sha256 })
            return
        }
        setRefusal(res)
    }

    const check = async (e: FormEvent) => {
        e.preventDefault()
        if (!address.trim()) return
        setBusy(true)
        setRefusal(null)
        try {
            await probe()
        } catch (err) {
            setRefusal({ ok: false, code: 'unreachable', message: errorText(err, 'Nothing answered at that address.') })
        } finally {
            setBusy(false)
        }
    }

    const signIn = async (e: FormEvent) => {
        e.preventDefault()
        if (step.at !== 'sign_in' || !username.trim() || !password) return
        if (!(await endRemote({ kind: 'add_account' }))) return
        setBusy(true)
        setError(null)
        try {
            await accounts.add({
                baseUrl: step.answer.base_url,
                username: username.trim(),
                password,
                trustSha256: step.trust,
                allowInsecureHttp: step.answer.insecure_http || undefined,
            })
            onDone()
        } catch (err) {
            setError(errorText(err, 'Sign-in failed.'))
            setBusy(false)
        }
    }

    switch (step.at) {
        case 'address': {
            const underField =
                refusal?.code === 'unreachable' || refusal?.code === 'not_vizier' ? refusal.message : undefined
            return (
                <form onSubmit={check} className="flex flex-col gap-16">
                    <BackLink onClick={onBack} />
                    <Header compact={compact} title="Which server?">The address you open Vizier at in a browser.</Header>
                    {refusal && !underField && (
                        <Notice tone="failed" title={refusal.code === 'incompatible_server' ? 'This server can’t be used with this app' : 'That server can’t be used'}>
                            {refusal.message}
                        </Notice>
                    )}
                    <TextField
                        label="Server address"
                        size="lg"
                        mono
                        value={address}
                        onChange={(e) => {
                            setAddress(e.target.value)
                            if (refusal) setRefusal(null)
                        }}
                        placeholder="vizier.example.com"
                        autoComplete="url"
                        spellCheck={false}
                        autoFocus
                        invalid={!!underField}
                        helper={underField ?? 'For example vizier.example.com or home.lan:9999.'}
                    />
                    {stayOn && (
                        <p className="type-small text-muted">
                            You stay on <b className="type-ui-medium text-fg">{stayOn}</b> until you’re signed in.
                        </p>
                    )}
                    <Button type="submit" variant="primary" size="lg" block loading={busy} disabled={!address.trim()}>
                        Continue
                    </Button>
                </form>
            )
        }
        case 'http':
            return (
                <div className="flex flex-col gap-16">
                    <Header compact={compact} title="This server doesn’t use HTTPS">
                        <span className="type-mono-sm">{host}</span> answered over plain HTTP.
                    </Header>
                    <Notice tone="retrying" icon="alert" title="Your password would cross the network unencrypted">
                        So would everything you and your agents say. Fine on a network you trust, like your home; not on public Wi-Fi.
                    </Notice>
                    <div className="grid grid-cols-2 gap-8">
                        <Button size="lg" onClick={toAddress}>
                            Back
                        </Button>
                        <Button variant="primary" size="lg" onClick={() => setStep({ at: 'sign_in', answer: step.answer, trust: step.trust })}>
                            Continue without HTTPS
                        </Button>
                    </div>
                </div>
            )
        case 'certificate': {
            const changed = !!step.previous
            return (
                <div className="flex flex-col gap-16">
                    <Header compact={compact} title={changed ? 'This server’s certificate changed' : 'Trust this certificate?'}>
                        <span className="type-mono-sm">{host}</span>{' '}
                        {changed ? 'showed a different certificate from the one you trusted.' : 'showed a certificate this computer doesn’t trust.'}
                    </Header>
                    <Notice tone={changed ? 'failed' : 'info'} icon="shield">
                        {changed
                            ? 'A server renewing its certificate looks like this, and so does an impostor. Trust the new one only if whoever runs the server says it changed.'
                            : 'That’s normal for a server at home or in a lab, and it’s also what an impostor looks like. Trust it only if you know this server.'}
                    </Notice>
                    <CertificateDetails
                        subject={step.certificate.subject}
                        issuer={step.certificate.issuer}
                        selfSigned={step.certificate.self_signed}
                        notAfter={step.certificate.not_after}
                        sha256={step.certificate.sha256}
                        previousSha256={step.previous}
                    />
                    <p className="type-small text-faint">Vizier remembers it and refuses a different certificate later. You can forget it in Settings › Desktop.</p>
                    <div className="grid grid-cols-2 gap-8">
                        <Button size="lg" onClick={toAddress}>
                            Back
                        </Button>
                        <Button
                            variant="primary"
                            size="lg"
                            onClick={() => {
                                // The fingerprint goes with the sign-in, which checks the server again
                                // through it; it is saved with the account only once sign-in succeeds.
                                const answer: ServerAnswer = {
                                    ok: true,
                                    base_url: `https://${host}`,
                                    version: '',
                                    api_version: { major: 0, minor: 0 },
                                    insecure_http: false,
                                    apps: false,
                                    features: [],
                                }
                                answered(answer, null)
                                setStep({ at: 'sign_in', answer, trust: step.certificate.sha256 })
                            }}
                        >
                            Trust and continue
                        </Button>
                    </div>
                </div>
            )
        }
        case 'sign_in':
            return (
                <form onSubmit={signIn} className="flex flex-col gap-16">
                    <BackLink onClick={toAddress} />
                    <Header compact={compact} title="Sign in">With the account you use on this server.</Header>
                    <ServerIdentity
                        host={hostOf(step.answer.base_url) || host}
                        detail={step.answer.version ? runsLine(step.answer) : undefined}
                        action={
                            <Button size="sm" onClick={toAddress}>
                                Change
                            </Button>
                        }
                    />
                    {/* The server's own words: it knows why it refused. */}
                    {error && <Notice tone="failed" title="Couldn’t sign you in">{error}</Notice>}
                    <TextField label="Username" size="lg" value={username} onChange={(e) => setUsername(e.target.value)} autoComplete="username" autoFocus />
                    <TextField
                        label="Password"
                        size="lg"
                        type="password"
                        value={password}
                        onChange={(e) => setPassword(e.target.value)}
                        autoComplete="current-password"
                        placeholder="Enter your password"
                        invalid={error !== null}
                    />
                    <Button type="submit" variant="primary" size="lg" block loading={busy} disabled={!username.trim() || !password}>
                        Sign in
                    </Button>
                    <p className="type-small text-faint">No account? Ask whoever runs this Vizier to invite you.</p>
                </form>
            )
    }
}
