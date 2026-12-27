import { EntryList, EntryRow, Icon, IntegrationLogo, MenuItem, MoreMenu, Skeleton, Switch } from '@vizier/design'
import { useEffect, useState } from 'react'
import { useParams } from 'react-router'
import type { ConversationKind, ConversationPage } from '../api/endpoints/conversations'
import { createIntegration, integrationKinds, updateIntegration, type IntegrationItem } from '../api/endpoints/integrations'
import { allows, canEditAgent, canManageIntegrations } from '../lib/access'
import { joinNames } from '../lib/connect'
import { useConversationCounts } from '../lib/useConversationCounts'
import { useIntegrationList } from '../lib/useIntegrationList'
import { count } from '../lib/format'
import { Connect, PLATFORMS, platformLabel, standing } from '../screens/integrations/ChannelSettings'
import { ConnectionsFrame } from '../screens/integrations/ConnectionsFrame'
import { IntegrationChanges } from '../screens/integrations/IntegrationChanges'
import { useTurnedOffLabel } from '../screens/integrations/TurnedOff'
import { PageEmpty, useGo } from '../screens/shared/Entries'
import { AgentSecretsProvider } from '../screens/secrets/SecretsProvider'
import { useAgents } from '../stores/agents'
import { hasCapability, useCapabilities } from '../stores/capabilities'
import { toast } from '../stores/toasts'

/** The platforms this build can connect to: each is its own `channel/<platform>` capability. */
export const builtPlatforms = (features: string[] | null) => PLATFORMS.filter((p) => hasCapability(features, `channel/${p.value}`))

/** What the page says when this build has no chat platform at all. */
export const NO_PLATFORMS_MESSAGE = `This server was built without ${joinNames(PLATFORMS.map((p) => p.label))}. The agent still talks in the WebUI.`

type Row = { key: string; kind: string; item?: IntegrationItem }

/** A row for every platform, connected or not. One this build lacks shows only if it is connected. */
export function channelRows(platforms: readonly { value: string }[], items: IntegrationItem[]): Row[] {
    const order: string[] = PLATFORMS.map((p) => p.value)
    const rows: Row[] = items.map((item) => ({ key: item.id, kind: item.kind, item }))
    for (const { value } of platforms) if (!items.some((i) => i.kind === value)) rows.push({ key: value, kind: value })
    return rows.sort((a, b) => order.indexOf(a.kind) - order.indexOf(b.kind))
}

type Counts = ConversationPage['counts'] | undefined
const countOf = (counts: Counts, kind: string) => counts?.[kind as ConversationKind] ?? 0
const conversationsIn = (n: number) => (n ? `${count(n)} ${n === 1 ? 'conversation' : 'conversations'}` : undefined)
const channelPath = (agentId: string, kind: string) => `/${agentId}/connections/channels/${kind}`
const Opens = () => <Icon name="chevron-right" size={14} tone="faint" />

/** Where the agent talks besides the WebUI. Someone who may read its chats but not manage its connections gets the chats alone. */
export default function IntegrationsChannels() {
    const { agentId = '' } = useParams()
    const agent = useAgents((s) => s.agents.find((a) => a.agent_id === agentId))
    if (agent && !canManageIntegrations(agent)) return <ChatsOnly agentId={agentId} />
    return (
        <AgentSecretsProvider agentId={agentId}>
            <Channels agentId={agentId} />
        </AgentSecretsProvider>
    )
}

/** One row per platform: a connected one leads to its own page, another opens to be connected. */
function Channels({ agentId }: { agentId: string }) {
    const go = useGo()
    const { data, error, reload } = useIntegrationList(agentId, 'channel')
    const agent = useAgents((s) => s.agents.find((a) => a.agent_id === agentId))
    const agentName = agent?.name ?? agentId
    const { counts } = useConversationCounts(agentId)
    const [off, setOff] = useState<string[]>([])
    useEffect(() => {
        // Not knowing only offers a platform the server would refuse, with its reason.
        integrationKinds('channel').then((kinds) => setOff(kinds.filter((k) => k.turned_off).map((k) => k.id)), () => {})
    }, [])
    const turnedOff = useTurnedOffLabel('channels')
    const built = builtPlatforms(useCapabilities((s) => s.features))
    const platforms = built.filter((p) => !off.includes(p.value))
    const [open, setOpen] = useState<Record<string, boolean>>({})
    const [changes, setChanges] = useState(false)

    const enable = async (item: IntegrationItem, enabled: boolean) => {
        try {
            await updateIntegration(item.id, { enabled })
            await reload()
        } catch (e) {
            toast.error('Couldn’t change the connection', e instanceof Error ? e.message : undefined)
        }
    }
    const connect = async (kind: string, settings: Record<string, unknown>) => {
        await createIntegration(agentId, { kind, name: platformLabel(kind), settings })
        await reload()
    }

    const row = ({ key, kind, item }: Row) => {
        const { fact, tone } = standing(item)
        const isOff = item?.status.state === 'turned_off'
        const chats = countOf(counts, kind)
        const common = { lead: <IntegrationLogo kind={kind} size={24} />, name: platformLabel(kind), detail: conversationsIn(chats), tone }
        // A platform that was disconnected keeps its page while it has chats to read.
        if (item || chats)
            return (
                <EntryRow
                    key={key}
                    {...common}
                    {...go(channelPath(agentId, kind))}
                    fact={
                        <span className="inline-flex items-center gap-12">
                            {fact}
                            <Opens />
                        </span>
                    }
                    off={isOff || (!!item && !item.enabled)}
                    action={
                        item && !isOff && (
                            <Switch
                                checked={item.enabled}
                                disabled={!item.can_edit}
                                aria-label={`${platformLabel(kind)} on`}
                                onCheckedChange={(enabled) => void enable(item, enabled)}
                            />
                        )
                    }
                />
            )
        return (
            <EntryRow key={key} {...common} fact={fact} open={!!open[kind]} onOpenChange={(o) => setOpen((s) => ({ ...s, [kind]: o }))}>
                {/* Nothing to open for someone who may not connect it. */}
                {data?.can_manage ? <Connect kind={kind} onConnect={(settings) => connect(kind, settings)} /> : undefined}
            </EntryRow>
        )
    }

    const rows = data ? channelRows(platforms, data.items) : []
    return (
        <ConnectionsFrame
            tab="channels"
            actions={
                rows.length > 0 && (
                    <MoreMenu label="More for Channels">
                        <MenuItem label="Recent changes" onClick={() => setChanges(true)} />
                    </MoreMenu>
                )
            }
        >
            {error && !data ? (
                <PageEmpty kind="error" title="Couldn’t load channels" message={error.message} />
            ) : !data ? (
                <Skeleton variant="rows" lines={3} />
            ) : rows.length === 0 && built.length > 0 ? (
                <PageEmpty
                    kind="empty"
                    icon="channels"
                    title="Chat platforms are turned off"
                    message={turnedOff ? <>{turnedOff}. The agent still talks in the WebUI.</> : 'An admin turned them off for every agent. The agent still talks in the WebUI.'}
                />
            ) : rows.length === 0 ? (
                <PageEmpty kind="empty" icon="channels" title="No chat platforms in this build" message={NO_PLATFORMS_MESSAGE} />
            ) : (
                <>
                    <EntryList aria-label="Channels" className="mt-0">
                        {rows.map(row)}
                        <OtherAgents agentId={agentId} counts={counts} />
                    </EntryList>
                    {data.items.length === 0 && <p className="pt-16 type-small text-faint">Connect one, and {agentName} answers there as well as here.</p>}
                </>
            )}

            <IntegrationChanges agentId={agentId} open={changes} onClose={() => setChanges(false)} />
        </ConnectionsFrame>
    )
}

/** Consultations are no platform's, but they are read in the same way. */
function OtherAgents({ agentId, counts }: { agentId: string; counts: Counts }) {
    const go = useGo()
    const chats = countOf(counts, 'consultation')
    if (!chats) return null
    return <EntryRow lead={<span className="grid size-24 place-items-center"><Icon name="consult" size={17} tone="muted" /></span>} name="Other agents" detail="What they asked this one" fact={<span className="inline-flex items-center gap-12">{conversationsIn(chats)}<Opens /></span>} {...go(channelPath(agentId, 'consultation'))} />
}

function ChatsOnly({ agentId }: { agentId: string }) {
    const go = useGo()
    const { counts, failed } = useConversationCounts(agentId)
    const kinds = PLATFORMS.filter((p) => countOf(counts, p.value))
    return (
        <ConnectionsFrame tab="channels" only>
            {failed ? (
                <PageEmpty kind="error" title="Couldn’t load channels" message="Open the page again to retry." />
            ) : !counts ? (
                <Skeleton variant="rows" lines={3} />
            ) : kinds.length === 0 && !countOf(counts, 'consultation') ? (
                <PageEmpty kind="empty" icon="channels" title="No conversations from other channels" message="What people say to this agent on chat platforms can be read here." />
            ) : (
                <EntryList aria-label="Channels" className="mt-0">
                    {kinds.map(({ value, label }) => (
                        <EntryRow key={value} lead={<IntegrationLogo kind={value} size={24} />} name={label} detail={conversationsIn(countOf(counts, value))} fact={<Opens />} {...go(channelPath(agentId, value))} />
                    ))}
                    <OtherAgents agentId={agentId} counts={counts} />
                </EntryList>
            )}
        </ConnectionsFrame>
    )
}

/** Whether the person may read this kind of conversation, as the server decides it. */
export const mayReadChannel = (agent: Parameters<typeof allows>[0], kind: string) =>
    kind === 'consultation' ? canEditAgent(agent) : allows(agent, 'read_platform_chats')
