import { Button, EntryList, EntryRow, PluginIcon, Skeleton } from '@vizier/design'
import { useNavigate } from 'react-router'
import { listPluginInstalls, listPlugins, type PluginInstall, type PluginView } from '../api/endpoints/plugins'
import { PERMISSIONS, useCan } from '../lib/access'
import { healthFact, isRunning, sourceText } from '../lib/plugins'
import { useHere } from '../lib/returnTo'
import { pluginIconSrc } from '../screens/integrations/KindLogo'
import { NO_ACCESS, usePolled } from '../screens/plugins/shared'
import { LoadFailed, NoAccess } from '../screens/settings/integrations/InstallPage'
import { PageEmpty, Section, Sections, useGo } from '../screens/shared/Entries'
import { PageFrame } from '../screens/shared/PageFrame'

const load = async () => {
    const [plugins, installs] = await Promise.all([listPlugins(), listPluginInstalls()])
    return { plugins, installs: installs.filter((i) => isRunning(i) || i.state === 'review') }
}
const settling = (p: PluginView) => ['preparing', 'starting', 'restarting', 'waiting'].includes(p.health.state)

/** The installed plugins, and those being installed. */
export default function SettingsPlugins() {
    const allowed = useCan(PERMISSIONS.plugins)
    const navigate = useNavigate()
    const here = useHere()
    const { value, failed, reload } = usePolled(load, (v) => v.plugins.some(settling) || v.installs.some(isRunning), allowed)

    if (!allowed) return <NoAccess title="Plugins" message={NO_ACCESS} />
    const add = (
        <Button variant="primary" icon="plus" onClick={() => void navigate('/settings/plugins/install', { state: here })}>
            Install plugin
        </Button>
    )
    const linked = value?.plugins.filter((p) => p.source.kind === 'link') ?? []
    const installed = value?.plugins.filter((p) => p.source.kind !== 'link') ?? []
    const empty = value && value.plugins.length + value.installs.length === 0
    return (
        <PageFrame title="Plugins" width="column" actions={empty ? undefined : add}>
            {!value ? (
                failed ? (
                    <LoadFailed what="plugins" onRetry={() => void reload()} />
                ) : (
                    <Skeleton lines={8} />
                )
            ) : empty ? (
                <PageEmpty icon="package" title="No plugins yet" message="A plugin can add tools, chat platforms, checks on what agents do, and changes to how Vizier looks." action={add} />
            ) : (
                <Sections>
                    {value.installs.length > 0 && (
                        <Section title="Being installed">
                            <EntryList aria-label="Being installed">
                                {value.installs.map((i) => (
                                    <InstallRow key={i.id} install={i} />
                                ))}
                            </EntryList>
                        </Section>
                    )}
                    {installed.length > 0 && (
                        <Section title="Installed" description="For the whole install. Which agents use them is set under Addons.">
                            <EntryList aria-label="Installed plugins">
                                {installed.map((p) => (
                                    <PluginEntry key={p.id} plugin={p} />
                                ))}
                            </EntryList>
                        </Section>
                    )}
                    {linked.length > 0 && (
                        <Section title="Linked" description="A folder run in place, for its author.">
                            <EntryList aria-label="Linked plugins">
                                {linked.map((p) => (
                                    <PluginEntry key={p.id} plugin={p} detail={sourceText(p.source)} />
                                ))}
                            </EntryList>
                        </Section>
                    )}
                </Sections>
            )}
        </PageFrame>
    )
}

function PluginEntry({ plugin, detail = plugin.summary }: { plugin: PluginView; detail?: string }) {
    const go = useGo()
    const { fact, tone } = healthFact(plugin.health)
    const others = plugin.needed_by.length
    return (
        <EntryRow
            lead={<PluginIcon src={pluginIconSrc(plugin.id)} />}
            name={plugin.name}
            detail={detail}
            fact={fact ?? (others > 0 ? `For ${others} other plugin${others === 1 ? '' : 's'}` : undefined)}
            tone={tone}
            off={!plugin.enabled}
            {...go(`/settings/plugins/${encodeURIComponent(plugin.id)}`)}
        />
    )
}

function InstallRow({ install }: { install: PluginInstall }) {
    const go = useGo()
    const what = { fetching: 'Being fetched', review: 'Waiting for your review', building: 'Being built', checking: 'Starting', ready: 'Ready', failed: 'Failed', cancelled: 'Cancelled' }[install.state]
    return (
        <EntryRow
            lead={<PluginIcon />}
            name={install.review?.name ?? install.plugin_id ?? sourceText(install.source)}
            detail={install.is_update ? 'An update' : `By ${install.started_by}`}
            fact={what}
            tone="waiting"
            {...go(`/settings/plugins/install/${install.id}`)}
        />
    )
}
