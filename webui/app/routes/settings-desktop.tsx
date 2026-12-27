import { Button, Dialog, EntryList, EntryRow, Notice, ProgressBar, Skeleton, Switch, TextField } from '@vizier/design'
import { useEffect, useState } from 'react'
import { Link } from 'react-router'
import { transport, type DesktopSettings } from '../api/transport'
import { errorCode, errorText, validPort } from '../lib/desktop'
import { installView } from '../lib/updateInstall'
import { AccountsSection, CertificatesSection } from '../screens/accounts/AccountsSettings'
import { OnDeviceSpeech } from '../screens/settings/OnDeviceSpeech'
import { Section, Sections } from '../screens/shared/Entries'
import { PageFrame } from '../screens/shared/PageFrame'
import { useDesktop } from '../stores/desktop'
import { endRemote } from '../stores/ending'
import { toast } from '../stores/toasts'

export default function SettingsDesktop() {
    const shell = transport.desktop
    const [settings, setSettings] = useState<DesktopSettings>()
    const [port, setPort] = useState('')
    const [baseUrl, setBaseUrl] = useState('')
    const [baseUrlProblem, setBaseUrlProblem] = useState<string>()
    const [problem, setProblem] = useState<string>()
    const [needsPassword, setNeedsPassword] = useState(false)
    const [confirmNetwork, setConfirmNetwork] = useState(false)
    const [url, setUrl] = useState<string>()
    const [update, setUpdate] = useState<string>()
    const [checking, setChecking] = useState(false)
    /** The version the last check offered; '' when it gave none. */
    const [available, setAvailable] = useState<string>()
    const install = useDesktop((s) => s.install)
    const installUpdate = useDesktop((s) => s.installUpdate)

    useEffect(() => {
        if (!shell) return
        shell.settingsGet().then(
            (s) => {
                setSettings(s)
                setPort(String(s.web_access.port))
                setBaseUrl(s.base_url ?? '')
            },
            (e) => setProblem(errorText(e, 'The settings could not be loaded.'))
        )
        let off: (() => void) | undefined
        void shell.onWebAccess((s) => setUrl(s.running ? s.url : undefined)).then((fn) => (off = fn))
        return () => off?.()
    }, [shell])

    if (!shell) return null

    const save = async (next: DesktopSettings) => {
        setProblem(undefined)
        setNeedsPassword(false)
        setBaseUrlProblem(undefined)
        try {
            const saved = await shell.settingsSet(next)
            setSettings(saved ?? next)
            if (saved) {
                setPort(String(saved.web_access.port))
                setBaseUrl(saved.base_url ?? '')
            }
        } catch (e) {
            if (errorCode(e) === 'password_required') setNeedsPassword(true)
            else if (errorCode(e) === 'invalid_base_url') setBaseUrlProblem(errorText(e, 'That address is not a valid URL.'))
            else setProblem(errorText(e, 'The settings could not be saved.'))
        }
    }

    const web = settings?.web_access
    // The workspace, web access and its address belong to the engine on this computer: on a
    // server account there is nothing of them to show (FR-013).
    const local = transport.authMode === 'desktop'

    return (
        <PageFrame title="Desktop" width="column">
            {problem && <Notice className="mb-24" tone="failed" title="Something went wrong">{problem}</Notice>}
            {!settings ? (
                <Skeleton variant="sections" />
            ) : (
                <>
                    <Sections>
                        <AccountsSection />
                        <CertificatesSection />
                        <OnDeviceSpeech />

                        {local && (
                            <Section title="Workspace" description="Where this app keeps agents, memory and files.">
                                <div className="flex flex-wrap items-center gap-12">
                                    <span className={`min-w-0 flex-1 break-all ${settings.workspace ? 'type-code text-fg' : 'type-ui text-fg'}`}>{settings.workspace ?? 'Default workspace'}</span>
                                    <Button
                                        onClick={() =>
                                            void endRemote({ kind: 'workspace' })
                                                .then((yes) => (yes ? shell.openWorkspace() : undefined))
                                                .catch((e) => setProblem(errorText(e, 'The workspace could not be opened.')))
                                        }
                                    >Open another</Button>
                                </div>
                            </Section>
                        )}

                        <Section title="Window">
                            <EntryList aria-label="Window">
                                <EntryRow
                                    name="Close to tray"
                                    detail="Agents and tasks keep running"
                                    action={<Switch aria-label="Close to tray" checked={settings.close_to_tray} onCheckedChange={(v) => void save({ ...settings, close_to_tray: v })} />}
                                />
                            </EntryList>
                        </Section>

                        <Section title="Updates">
                            <EntryList aria-label="Updates">
                                <EntryRow
                                    name="Check for updates on start"
                                    action={
                                        <Switch
                                            aria-label="Check for updates on start"
                                            checked={settings.updates.check_on_start}
                                            onCheckedChange={(v) => void save({ ...settings, updates: { check_on_start: v } })}
                                        />
                                    }
                                />
                            </EntryList>
                            <div className="flex flex-col gap-14 pt-12">
                                {install && <ProgressBar {...installView(install)} />}
                                {install?.progress.stage === 'failed' ? (
                                    <Button className="self-start" onClick={() => void installUpdate(install.version)}>
                                        Try again
                                    </Button>
                                ) : (
                                    !install && (
                                        <div className="flex flex-wrap items-center gap-12">
                                            <Button
                                                variant="secondary"
                                                loading={checking}
                                                onClick={async () => {
                                                    setChecking(true)
                                                    try {
                                                        const info = await shell.updateCheck()
                                                        setAvailable(info.available ? info.version ?? '' : undefined)
                                                        setUpdate(info.available ? `Version ${info.version} is available.` : 'Vizier is up to date.')
                                                        if (info.available) toast.info(`Vizier ${info.version} is available`)
                                                    } catch (e) {
                                                        setAvailable(undefined)
                                                        setUpdate(errorText(e, 'The update check failed.'))
                                                    } finally {
                                                        setChecking(false)
                                                    }
                                                }}
                                            >
                                                Check for updates
                                            </Button>
                                            {update && <span className="type-ui text-muted" role="status">{update}</span>}
                                            {available !== undefined && (
                                                <Button onClick={() => void installUpdate(available || undefined)}>Install and restart</Button>
                                            )}
                                        </div>
                                    )
                                )}
                            </div>
                        </Section>

                        {local && (
                            <>
                                <Section title="Web access" description="Open Vizier in a browser too. Off by default.">
                                    {needsPassword && (
                                        <Notice tone="failed" title="Set a password first">
                                            Web access needs a password. <Link className="underline" to="/settings/profile">Set a password</Link>.
                                        </Notice>
                                    )}
                                    <EntryList aria-label="Web access">
                                        <EntryRow
                                            name="Allow access from a browser"
                                            action={
                                                <Switch
                                                    aria-label="Allow access from a browser"
                                                    checked={web!.enabled}
                                                    onCheckedChange={(v) => void save({ ...settings, web_access: { ...web!, enabled: v } })}
                                                />
                                            }
                                        />
                                        {web!.enabled && (
                                            <EntryRow
                                                name="Allow other devices on the network"
                                                detail={web!.allow_network ? undefined : 'Off: only this computer can open it'}
                                                action={
                                                    <Switch
                                                        aria-label="Allow other devices on the network"
                                                        checked={web!.allow_network}
                                                        onCheckedChange={(v) => (v ? setConfirmNetwork(true) : void save({ ...settings, web_access: { ...web!, allow_network: false } }))}
                                                    />
                                                }
                                            />
                                        )}
                                    </EntryList>
                                    {web!.enabled && (
                                        <div className="flex flex-col gap-8 pt-12">
                                            <div className="flex items-end gap-8">
                                                <TextField className="w-120" label="Port" inputMode="numeric" value={port} invalid={!validPort(Number(port))} onChange={(e) => setPort(e.target.value)} />
                                                {/* Centred on the field's height, so the two sit on one line. */}
                                                <div className="flex h-40 items-center">
                                                    <Button
                                                        disabled={!validPort(Number(port)) || Number(port) === web!.port}
                                                        onClick={() => void save({ ...settings, web_access: { ...web!, port: Number(port) } })}
                                                    >
                                                        Apply
                                                    </Button>
                                                </div>
                                            </div>
                                            {url && (
                                                <p className="type-small text-faint" role="status">
                                                    Running at <code className="type-mono-sm">{url}</code>
                                                </p>
                                            )}
                                        </div>
                                    )}
                                </Section>

                                <Section title="Address" description="The public URL people use to reach this Vizier.">
                                    <TextField
                                        label="Base URL"
                                        type="url"
                                        mono
                                        placeholder="https://vizier.example.com"
                                        value={baseUrl}
                                        invalid={baseUrlProblem !== undefined}
                                        helper={baseUrlProblem ?? 'Leave empty if it isn’t set. Applies the next time Vizier starts.'}
                                        onChange={(e) => {
                                            setBaseUrl(e.target.value)
                                            setBaseUrlProblem(undefined)
                                        }}
                                    />
                                    <Button
                                        className="self-start"
                                        disabled={baseUrl.trim() === (settings.base_url ?? '')}
                                        onClick={() => void save({ ...settings, base_url: baseUrl.trim() || null })}
                                    >
                                        Save
                                    </Button>
                                </Section>
                            </>
                        )}
                    </Sections>

                    <Dialog
                        open={confirmNetwork}
                        tone="danger"
                        title="Allow other devices?"
                        message="Traffic is not encrypted, and anyone on this network can reach the sign-in page. Use this only on a network you trust."
                        confirmLabel="Allow"
                        onConfirm={() => {
                            setConfirmNetwork(false)
                            void save({ ...settings, web_access: { ...web!, allow_network: true } })
                        }}
                        onCancel={() => setConfirmNetwork(false)}
                    />
                </>
            )}
        </PageFrame>
    )
}
