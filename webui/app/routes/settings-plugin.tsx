import { Button, EntryList, EntryRow, KeyValueList, MenuDivider, MenuItem, MoreMenu, Notice, PluginHead, PluginIcon, SettingsFold, Skeleton, Status, TextField } from '@vizier/design'
import { useState } from 'react'
import { useNavigate, useParams } from 'react-router'
import { ApiError } from '../api/client'
import {
    getPlugin,
    goBackPlugin,
    pluginOutput,
    removePlugin,
    restartPlugin,
    startPluginInstall,
    updatePlugin,
    type Consequences,
    type PluginDetail,
    type PluginPatch,
} from '../api/endpoints/plugins'
import { PERMISSIONS, useCan } from '../lib/access'
import { absoluteTime } from '../lib/format'
import { asksFor, bringsWith, consequenceQuestion, HEALTH_STATUS, healthTrouble, sourceText, versions } from '../lib/plugins'
import { AddonField } from '../screens/integrations/AddonForm'
import { pluginIconSrc } from '../screens/integrations/KindLogo'
import { aboutOf, Facts, isLink, NO_ACCESS, Output, PLUGINS, Programs, usePolled } from '../screens/plugins/shared'
import { messageOf } from '../screens/secrets/SecretForm'
import { GlobalSecretsProvider } from '../screens/secrets/SecretsProvider'
import { LoadFailed, NoAccess, Usage, useQuestion } from '../screens/settings/integrations/InstallPage'
import { FormBar, Section, Sections, useGo } from '../screens/shared/Entries'
import { Markdown } from '../screens/shared/Markdown'
import { PageFrame } from '../screens/shared/PageFrame'
import { toast } from '../stores/toasts'

/** One plugin: how it does, what it may do, its settings, what it printed and its versions. */
export default function SettingsPlugin() {
    const { plugin: id = '' } = useParams()
    const allowed = useCan(PERMISSIONS.plugins)
    if (!allowed) return <NoAccess title="Plugins" message={NO_ACCESS} />
    return (
        <GlobalSecretsProvider>
            <OnePlugin key={id} id={id} />
        </GlobalSecretsProvider>
    )
}

function OnePlugin({ id }: { id: string }) {
    const navigate = useNavigate()
    const { value: detail, failed, set, reload } = usePolled(
        () => getPlugin(id),
        (d) => d.plugin.enabled && d.plugin.health.state !== 'ready'
    )
    const { ask, dialog } = useQuestion()
    const [busy, setBusy] = useState<string>()

    const run = async (what: string, wrong: string, work: () => Promise<PluginDetail | void>) => {
        setBusy(what)
        try {
            const next = await work()
            if (next) set(next)
        } catch (e) {
            toast.error(wrong, messageOf(e, 'Try again.'))
        } finally {
            setBusy(undefined)
        }
    }
    /** A change that may reach further: the server says how far, and the person answers. */
    const asked = (what: 'off' | 'remove', work: (confirm?: string) => Promise<PluginDetail | void>) => {
        const wrong = what === 'off' ? 'It was not turned off' : 'It was not removed'
        const attempt = async (confirm?: string): Promise<PluginDetail | void> => {
            try {
                return await work(confirm)
            } catch (e) {
                if (!(e instanceof ApiError) || e.code !== 'needs_confirming') throw e
                const by = e.data as Consequences
                ask(consequenceQuestion(name, what, by), () => void run(what, wrong, () => attempt(by.confirm)), true)
            }
        }
        void run(what, wrong, () => attempt())
    }

    const name = detail?.plugin.name ?? 'Plugin'
    const on = detail?.plugin.enabled
    const linked = detail?.plugin.source.kind === 'link'
    const update = () =>
        run('update', 'It could not be looked for', async () => {
            const install = await startPluginInstall({ update: id })
            void navigate(`/settings/plugins/install/${install.id}`)
        })
    const remove = () => {
        const gone = async (confirm?: string) => {
            await removePlugin(id, confirm)
            toast.success(`${name} removed`)
            void navigate(PLUGINS.href)
        }
        // Without anything else affected the server doesn't ask, but removing deletes files.
        if (detail && detail.plugin.agents.length === 0 && detail.plugin.needed_by.length === 0)
            return ask(consequenceQuestion(name, 'remove', { confirm: '', agents: 0, lifts_policy: false, turns_off: [], goes_on_without: [] }), () => asked('remove', gone), true)
        asked('remove', gone)
    }

    return (
        <PageFrame
            title={name}
            width="column"
            back={PLUGINS}
            actions={
                detail && (
                    <>
                        {!on && (
                            <Button variant="primary" loading={busy === 'on'} onClick={() => void run('on', 'It was not turned on', () => updatePlugin(id, { enabled: true }))}>
                                Turn on
                            </Button>
                        )}
                        <MoreMenu label={`More for ${name}`}>
                            {on && <MenuItem icon="refresh" label="Start again" onClick={() => void run('restart', 'It was not started again', () => restartPlugin(id))} />}
                            {!linked && <MenuItem icon="download" label="Check for updates" onClick={() => void update()} />}
                            {on && <MenuItem icon="ban" label="Turn off" onClick={() => asked('off', (confirm) => updatePlugin(id, { enabled: false, confirm }))} />}
                            <MenuDivider />
                            <MenuItem icon="trash" label="Remove" tone="danger" onClick={remove} />
                        </MoreMenu>
                    </>
                )
            }
        >
            {!detail ? (
                failed ? (
                    <LoadFailed what="this plugin" onRetry={() => void reload()} />
                ) : (
                    <Skeleton lines={8} />
                )
            ) : (
                <Body
                    detail={detail}
                    busy={busy}
                    onRestart={() => void run('restart', 'It was not started again', () => restartPlugin(id))}
                    onGoBack={() => void run('back', 'It didn’t go back', () => goBackPlugin(id))}
                    onSave={async (patch) => {
                        set(await updatePlugin(id, patch))
                        toast.success(`${name} saved`)
                    }}
                />
            )}
            {dialog}
        </PageFrame>
    )
}

type BodyProps = { detail: PluginDetail; busy?: string; onRestart: () => void; onGoBack: () => void; onSave: (patch: PluginPatch) => Promise<void> }

function Body({ detail, busy, onRestart, onGoBack, onSave }: BodyProps) {
    const { plugin, current, previous } = detail
    const go = useGo()
    const trouble = healthTrouble(plugin.health)
    const [state, words] = HEALTH_STATUS[plugin.health.state]
    const asks = asksFor({ adds: plugin.adds, hooks: detail.hooks })
    const brings = bringsWith(plugin.adds, plugin.for_agents)
    const model = plugin.adds.some((t) => t.kind === 'model')
    return (
        <>
            {trouble && (
                <Notice
                    tone={plugin.health.state === 'failed' || plugin.health.state === 'unmet' ? 'failed' : 'retrying'}
                    className="mb-24"
                    title={trouble.title}
                    actions={
                        <Button size="sm" loading={busy === 'restart'} onClick={onRestart}>
                            Start now
                        </Button>
                    }
                >
                    {trouble.detail}
                </Notice>
            )}
            <PluginHead icon={pluginIconSrc(plugin.id)} name={plugin.name} version={current.version} summary={plugin.summary} meta={aboutOf(detail)} />
            <Sections>
                <Section title="State">
                    <KeyValueList
                        items={[
                            { label: 'State', value: <Status state={state} label={words} font="sans" /> },
                            ...(detail.nodes.length > 1 ? detail.nodes.map((n) => ({ label: `On ${n.node}`, value: HEALTH_STATUS[n.health.state][1] })) : []),
                            ...(plugin.for_agents ? [{ label: 'Agents', value: <Usage agents={plugin.agents} on={plugin.enabled} what={plugin.name} page="addons" /> }] : []),
                        ]}
                    />
                </Section>
                <Settings key={JSON.stringify([detail.settings, detail.limits])} detail={detail} model={model} onSave={onSave} />
                {asks.length > 0 && (
                    <Section title="What it may do">
                        <Facts facts={asks} label="What it may do" />
                    </Section>
                )}
                {brings.length > 0 && (
                    <Section title="What it adds">
                        <Facts facts={brings} label="What it adds" />
                    </Section>
                )}
                {detail.needs.length > 0 && (
                    <Section title="Needs">
                        <EntryList aria-label="Plugins it needs">
                            {detail.needs.map((n) => (
                                <EntryRow
                                    key={n.id}
                                    lead={<PluginIcon src={pluginIconSrc(n.id)} />}
                                    name={n.name ?? n.id}
                                    detail={n.why ?? (n.wanted === '*' ? undefined : `Version ${versions(n.wanted)}`)}
                                    fact={n.installed ?? 'Not installed'}
                                    tone={n.met || n.optional ? undefined : 'failed'}
                                    {...(n.installed && go(`/settings/plugins/${encodeURIComponent(n.id)}`))}
                                />
                            ))}
                        </EntryList>
                    </Section>
                )}
                {plugin.needed_by.length > 0 && (
                    <Section title="Needed by">
                        <p className="type-ui-para text-fg">{plugin.needed_by.join(', ')}</p>
                    </Section>
                )}
                {detail.programs.length > 0 && (
                    <Section title="On the server" description="Programs it uses.">
                        <Programs programs={detail.programs} approved />
                    </Section>
                )}
                <Section title="Output" description="The last lines. Secrets are taken out.">
                    <Output label={`What ${plugin.name} printed`} ask={(after) => pluginOutput(plugin.id, after)} live={plugin.enabled} className="max-h-240" />
                </Section>
                <Section title="Versions">
                    <EntryList aria-label="Versions">
                        <EntryRow mono name={current.version} detail="In use" fact={absoluteTime(current.approved_at, true)} />
                        {previous && (
                            <EntryRow
                                mono
                                name={previous.version}
                                detail="Kept"
                                fact={absoluteTime(previous.approved_at, true)}
                                action={
                                    <Button size="sm" loading={busy === 'back'} onClick={onGoBack}>
                                        Go back
                                    </Button>
                                }
                            />
                        )}
                    </EntryList>
                </Section>
                <Section title="Details">
                    <KeyValueList
                        items={[
                            { label: 'From', value: <span className="type-code">{sourceText(plugin.source)}</span> },
                            ...(current.commit ? [{ label: 'Commit', value: <span className="type-code">{current.commit.slice(0, 12)}</span> }] : []),
                            { label: 'Installed', value: `By ${detail.installed_by}, ${absoluteTime(detail.installed_at, true)}` },
                            { label: 'Runs', value: detail.one_for_each_agent ? 'One copy for each agent' : 'One copy for all agents' },
                        ]}
                    />
                </Section>
                {detail.description && !isLink(detail.description) && (
                    <SettingsFold label="Its description">
                        <Markdown>{detail.description}</Markdown>
                    </SettingsFold>
                )}
            </Sections>
        </>
    )
}

/** The settings for the whole install, and what asking models may cost. */
function Settings({ detail, model, onSave }: { detail: PluginDetail; model: boolean; onSave: BodyProps['onSave'] }) {
    const [values, setValues] = useState(detail.settings)
    const [cost, setCost] = useState(String(detail.limits.daily_cost ?? ''))
    const [saving, setSaving] = useState(false)
    const [error, setError] = useState<string>()
    if (detail.fields.length === 0 && !model) return null
    const costChanged = cost !== String(detail.limits.daily_cost ?? '')
    const changed = JSON.stringify(values) !== JSON.stringify(detail.settings) || costChanged
    const amount = Number(cost)
    const wrong = cost.trim() === '' || !Number.isFinite(amount) || amount < 0
    return (
        <Section title="Settings" description="For the whole install. Agents’ own are set under Addons.">
            {detail.missing.length > 0 && <p className="type-small text-retrying">Something it needs isn’t filled in yet.</p>}
            <div className="flex flex-col gap-16">
                {detail.fields.map((f) => (
                    <AddonField key={f.key} field={f} locked={false} stored={undefined} value={values[f.key] ?? f.default} onChange={(value) => setValues((v) => ({ ...v, [f.key]: value }))} />
                ))}
                {model && <TextField label="Daily limit for asking models" type="number" min={0} step={0.1} suffix="US dollars" value={cost} invalid={wrong} helper="For all agents together. Once it is reached, the plugin waits until tomorrow." onChange={(e) => setCost(e.target.value)} />}
            </div>
            {changed && (
                <FormBar
                    message="Applies from each agent’s next turn."
                    discardLabel="Discard"
                    disabled={model && wrong}
                    saving={saving}
                    error={error}
                    onDiscard={() => {
                        setValues(detail.settings)
                        setCost(String(detail.limits.daily_cost ?? ''))
                        setError(undefined)
                    }}
                    onSave={() => {
                        setSaving(true)
                        setError(undefined)
                        onSave({ settings: values, ...(costChanged && { limits: { ...detail.limits, daily_cost: amount } }) })
                            .catch((e) => setError(messageOf(e, 'It could not be saved.')))
                            .finally(() => setSaving(false))
                    }}
                />
            )}
        </Section>
    )
}
