import { Button, EmptyState, PluginHead, Skeleton, StepBar } from '@vizier/design'
import { useState } from 'react'
import { useNavigate, useParams } from 'react-router'
import {
    approvePluginInstall,
    cancelPluginInstall,
    checkPluginInstall,
    getPlugin,
    getPluginInstall,
    installOutput,
    retryPluginInstall,
    startPluginInstall,
    type PluginInstall,
} from '../api/endpoints/plugins'
import { PERMISSIONS, useCan } from '../lib/access'
import { blockerText, isRunning, STEPS, stepOf } from '../lib/plugins'
import { pluginIconSrc } from '../screens/integrations/KindLogo'
import { Review } from '../screens/plugins/Review'
import { NO_ACCESS, Output, PLUGINS, usePolled } from '../screens/plugins/shared'
import { emptySource, isEntered, Source, toSource } from '../screens/plugins/Source'
import { messageOf } from '../screens/secrets/SecretForm'
import { GlobalSecretsProvider } from '../screens/secrets/SecretsProvider'
import { AddonPolicy } from '../screens/settings/integrations/AddonPolicy'
import { NoAccess } from '../screens/settings/integrations/InstallPage'
import { Section, Sections } from '../screens/shared/Entries'
import { PageFrame } from '../screens/shared/PageFrame'
import { toast } from '../stores/toasts'

/** Installing or updating a plugin: where it is, what it may do, building it, and who gets it. */
export default function SettingsPluginsAdd() {
    const { install: id } = useParams()
    const allowed = useCan(PERMISSIONS.plugins)
    if (!allowed) return <NoAccess title="Plugins" message={NO_ACCESS} />
    return <GlobalSecretsProvider>{id ? <Install key={id} id={id} /> : <Begin />}</GlobalSecretsProvider>
}

function Frame({ title, step, actions, children }: { title: string; step: number; actions?: React.ReactNode; children: React.ReactNode }) {
    return (
        <PageFrame title={title} width="column" back={PLUGINS} actions={actions}>
            {/* Where it is, not a way to jump: each step follows from the one before. */}
            <ol aria-label="Steps" className="flex flex-wrap gap-x-20 gap-y-4 pb-20">
                {STEPS.map((label, i) => (
                    <li key={label} aria-current={i === step ? 'step' : undefined} className={i === step ? 'type-ui-medium text-fg' : 'type-ui text-faint'}>
                        {i + 1}. {label}
                        {i < step && <span className="sr-only"> (done)</span>}
                    </li>
                ))}
            </ol>
            {children}
        </PageFrame>
    )
}

function Begin() {
    const navigate = useNavigate()
    const [source, setSource] = useState(emptySource)
    const [busy, setBusy] = useState(false)
    const [problem, setProblem] = useState<string>()
    const go = async () => {
        setBusy(true)
        setProblem(undefined)
        try {
            const install = await startPluginInstall({ source: await toSource(source) })
            void navigate(`/settings/plugins/install/${install.id}`, { replace: true })
        } catch (e) {
            setProblem(messageOf(e, 'It could not be fetched.'))
            setBusy(false)
        }
    }
    return (
        <Frame title="Install plugin" step={0}>
            <Source
                value={source}
                problem={problem}
                onChange={(next) => {
                    setProblem(undefined)
                    setSource(next)
                }}
            />
            <Foot message="Fetched and read, not run." backLabel="Cancel" onBack={() => void navigate(PLUGINS.href)} nextLabel="Continue" onNext={() => void go()} nextDisabled={!isEntered(source)} busy={busy} />
        </Frame>
    )
}

const Foot = (props: React.ComponentProps<typeof StepBar>) => <StepBar className="sticky bottom-0 mt-auto" {...props} />

function Install({ id }: { id: string }) {
    const navigate = useNavigate()
    const canPolicy = useCan(PERMISSIONS.integrations)
    const { value: install, failed, set, reload } = usePolled(
        () => getPluginInstall(id),
        (i) => isRunning(i)
    )
    const [settings, setSettings] = useState<Record<string, unknown>>()
    const [doing, setDoing] = useState<'approve' | 'check' | 'cancel' | 'retry'>()
    const [error, setError] = useState<string>()
    const leave = () => void navigate(PLUGINS.href)

    const act = async (what: NonNullable<typeof doing>, run: () => Promise<PluginInstall>) => {
        setDoing(what)
        setError(undefined)
        try {
            set(await run())
        } catch (e) {
            setError(messageOf(e, 'That didn’t work. Try again.'))
            void reload()
        } finally {
            setDoing(undefined)
        }
    }

    // An update keeps what is set now; a new plugin starts from its defaults.
    const review = install?.review
    const begins = review && Object.fromEntries(review.fields.filter((f) => f.default !== undefined).map((f) => [f.key, f.default]))
    const { value: installed } = usePolled(
        () => getPlugin(install?.plugin_id ?? ''),
        () => false,
        !!install?.is_update && !!install.plugin_id
    )
    const values = settings ?? { ...begins, ...installed?.settings }

    const name = review?.name ?? installed?.plugin.name
    const title = install?.is_update ? `Update ${name ?? 'plugin'}` : 'Install plugin'
    if (!install) {
        return (
            <Frame title={title} step={1}>
                {failed ? <EmptyState kind="error" title="This install is gone" message="Finished ones are cleared away after a day." action={<Button onClick={() => void navigate('/settings/plugins/install')}>Start again</Button>} /> : <Skeleton lines={8} />}
            </Frame>
        )
    }
    const step = stepOf(install)

    if (install.state === 'ready') {
        const forAgents = !!installed?.plugin.for_agents || !!review?.adds.some((t) => ['tool', 'hook', 'guard'].includes(t.kind)) || !!review?.runs
        const page = `/settings/plugins/${encodeURIComponent(install.plugin_id ?? '')}`
        return (
            // Up there because saving who gets it has a bar of its own.
            <Frame title={title} step={step} actions={<Button onClick={() => void navigate(page)}>Open plugin</Button>}>
                <PluginHead icon={pluginIconSrc(install.plugin_id ?? '')} name={`${name} is ${install.is_update ? 'updated' : 'installed'}`} version={review?.version} summary={install.is_update ? 'The new version runs now. You can go back on its page.' : 'It started. Now decide which agents use it.'} />
                {!install.is_update && forAgents && (canPolicy ? <AddonPolicy id={install.plugin_id ?? ''} fresh /> : <p className="type-ui-para text-muted">Owners can add it on their agent’s Addons page.</p>)}
            </Frame>
        )
    }
    if (install.state === 'cancelled') {
        return (
            <Frame title={title} step={step}>
                <EmptyState icon="package" title="Cancelled" message={install.is_update ? 'The installed version wasn’t touched.' : 'Nothing was installed.'} action={<Button loading={doing === 'retry'} onClick={() => void act('retry', () => retryPluginInstall(id))}>Try again</Button>} />
            </Frame>
        )
    }
    if (install.state === 'failed' && install.problem?.code === 'up_to_date') {
        return (
            <Frame title={title} step={step}>
                <EmptyState icon="circle-check" title="It is up to date" message="What is there is the version you have." action={<Button onClick={() => void navigate(`/settings/plugins/${encodeURIComponent(install.plugin_id ?? '')}`)}>Back to {name ?? 'the plugin'}</Button>} />
            </Frame>
        )
    }
    if (step === 2) {
        const bad = install.state === 'failed'
        return (
            <Frame title={title} step={step}>
                <Sections>
                    <Section title={bad ? 'It didn’t work' : install.state === 'checking' ? `Starting ${name}` : `Building ${name}`} description={bad ? (install.is_update ? 'The installed version runs as before.' : 'Nothing was installed.') : 'You can leave this page.'}>
                        {bad && install.problem && (
                            <p role="alert" className="type-ui-para text-failed-text wrap-anywhere">
                                {install.problem.message}
                            </p>
                        )}
                        <Output label="Build output" ask={(after) => installOutput(id, after)} live={!bad} />
                    </Section>
                </Sections>
                {bad ? (
                    <Foot error={error} backLabel="Close" onBack={leave} nextLabel="Try again" busy={doing === 'retry'} onNext={() => void act('retry', () => retryPluginInstall(id))} />
                ) : (
                    <Foot error={error} backLabel="Cancel" backDisabled={doing !== undefined} onBack={() => void act('cancel', () => cancelPluginInstall(id))} />
                )}
            </Frame>
        )
    }
    if (!review) {
        const bad = install.state === 'failed'
        return (
            <Frame title={title} step={step}>
                {bad ? (
                    <EmptyState
                        kind="error"
                        title={install.problem?.code === 'manifest' ? 'Its manifest has a mistake' : 'It can’t be read'}
                        message={install.problem?.message ?? 'It could not be fetched.'}
                        action={<Button onClick={() => void navigate('/settings/plugins/install')}>Change the source</Button>}
                    />
                ) : (
                    <>
                        <p role="status" className="type-ui text-muted">
                            Fetching it. Nothing of it is run.
                        </p>
                        <Skeleton lines={6} className="mt-20" />
                    </>
                )}
                <Foot
                    error={error}
                    backLabel={bad ? 'Close' : 'Cancel'}
                    backDisabled={doing !== undefined}
                    onBack={() => (bad ? leave() : void act('cancel', () => cancelPluginInstall(id)))}
                    {...(bad && { nextLabel: 'Try again', busy: doing === 'retry', onNext: () => void act('retry', () => retryPluginInstall(id)) })}
                />
            </Frame>
        )
    }

    const missing = review.fields.filter((f) => f.required && isEmpty(values[f.key]))
    const blocked = blockerText(review)
    return (
        <Frame title={title} step={step}>
            <Review
                install={install}
                review={review}
                settings={values}
                onSettings={setSettings}
                checking={doing === 'check'}
                onCheck={() => void act('check', () => checkPluginInstall(id))}
                onNeeded={(needed) => {
                    const source = review.needs.find((n) => n.id === needed)?.source
                    if (!source) return
                    startPluginInstall({ source }).then(
                        (next) => void navigate(`/settings/plugins/install/${next.id}`),
                        (e) => toast.error('It could not be fetched', messageOf(e, 'Try again.'))
                    )
                }}
            />
            <Foot
                message={blocked ? undefined : missing.length > 0 ? `Fill in ${missing.map((f) => f.label).join(', ')}.` : install.is_update ? undefined : 'No agent uses it until you say so.'}
                error={error}
                backLabel="Cancel"
                backDisabled={doing !== undefined}
                onBack={() => void act('cancel', () => cancelPluginInstall(id)).then(leave)}
                nextLabel={review.commands.length > 0 ? 'Approve and build' : 'Approve and install'}
                nextDisabled={!!blocked || missing.length > 0 || doing !== undefined}
                busy={doing === 'approve'}
                onNext={() => void act('approve', () => approvePluginInstall(id, { fingerprint: install.fingerprint ?? '', settings: values }))}
            />
        </Frame>
    )
}

const isEmpty = (value: unknown) => value == null || value === '' || (Array.isArray(value) && value.length === 0)
