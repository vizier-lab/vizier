import { FilterTabs, Skeleton, Switch } from '@vizier/design'
import { useState } from 'react'
import { Navigate, useParams, useSearchParams } from 'react-router'
import type { ConversationKind } from '../api/endpoints/conversations'
import { createIntegration, removeIntegration, updateIntegration, type IntegrationItem } from '../api/endpoints/integrations'
import { canManageIntegrations } from '../lib/access'
import { useIntegrationList } from '../lib/useIntegrationList'
import { ChannelConversations } from '../screens/integrations/ChannelConversations'
import { Connect, Connection, PLATFORMS, platformLabel, standing } from '../screens/integrations/ChannelSettings'
import { ConfirmDialog } from '../screens/shared/ConfirmDialog'
import { PageEmpty } from '../screens/shared/Entries'
import { PageFrame } from '../screens/shared/PageFrame'
import { AgentSecretsProvider } from '../screens/secrets/SecretsProvider'
import { useAgents } from '../stores/agents'
import { toast } from '../stores/toasts'
import { mayReadChannel } from './integrations-channels'

type Tab = 'settings' | 'conversations'

/** One channel of an agent: how it is connected, and what was said there. */
export default function IntegrationsChannel() {
    const { agentId = '', kind = '' } = useParams()
    const [params, setParams] = useSearchParams()
    const agent = useAgents((s) => s.agents.find((a) => a.agent_id === agentId))
    const consultations = kind === 'consultation'
    const channels = `/${agentId}/connections/channels`
    if (!consultations && !PLATFORMS.some((p) => p.value === kind)) return <Navigate to={channels} replace />

    const tabs: { value: Tab; label: string }[] = [
        ...(!consultations && canManageIntegrations(agent) ? [{ value: 'settings' as const, label: 'Settings' }] : []),
        ...(mayReadChannel(agent, kind) ? [{ value: 'conversations' as const, label: 'Conversations' }] : []),
    ]
    const tab = tabs.find((t) => t.value === params.get('tab'))?.value ?? tabs[0]?.value
    return (
        <PageFrame title={consultations ? 'Other agents' : platformLabel(kind)} width="column" back={{ href: channels, label: 'Channels' }}>
            {tabs.length > 1 && (
                <FilterTabs
                    aria-label={platformLabel(kind)}
                    className="mb-16 self-start"
                    options={tabs}
                    value={tab}
                    onChange={(t) => setParams(t === 'settings' ? {} : { tab: t }, { replace: true })}
                />
            )}
            {!agent ? (
                <Skeleton variant="sections" />
            ) : tab === 'settings' ? (
                <AgentSecretsProvider agentId={agentId}>
                    <Settings key={kind} agentId={agentId} kind={kind} />
                </AgentSecretsProvider>
            ) : tab === 'conversations' ? (
                <ChannelConversations key={`${agentId}/${kind}`} agentId={agentId} kind={kind as ConversationKind} />
            ) : (
                <PageEmpty kind="empty" icon="lock" title="You can’t open this channel" message="Ask the agent’s owner for access to its chats." />
            )}
        </PageFrame>
    )
}

function Settings({ agentId, kind }: { agentId: string; kind: string }) {
    const { data, error, reload } = useIntegrationList(agentId, 'channel')
    const [deleting, setDeleting] = useState<IntegrationItem | null>(null)
    const change = async (what: Promise<unknown>, failure: string) => {
        try {
            await what
            await reload()
        } catch (e) {
            toast.error(failure, e instanceof Error ? e.message : undefined)
        }
    }
    if (error && !data) return <PageEmpty kind="error" title="Couldn’t load the settings" message={error.message} />
    if (!data) return <Skeleton variant="sections" />
    const item = data.items.find((i) => i.kind === kind)
    if (!item)
        return data.can_manage ? (
            <Connect
                kind={kind}
                onConnect={async (settings) => {
                    await createIntegration(agentId, { kind, name: platformLabel(kind), settings })
                    await reload()
                }}
            />
        ) : (
            <p className="type-ui text-muted">{platformLabel(kind)} is not connected.</p>
        )
    const { fact, tone } = standing(item)
    return (
        <div className="flex min-w-0 flex-col gap-14">
            <div className="flex min-h-42 items-center gap-12">
                <span className="min-w-0 flex-1 type-ui-medium text-fg">Answer on {platformLabel(kind)}</span>
                <span className={`type-small ${tone === 'failed' ? 'text-failed-text' : tone === 'waiting' ? 'text-retrying' : 'text-faint'}`}>{fact}</span>
                {item.status.state !== 'turned_off' && (
                    <Switch
                        checked={item.enabled}
                        disabled={!item.can_edit}
                        aria-label={`${platformLabel(kind)} on`}
                        onCheckedChange={(enabled) => void change(updateIntegration(item.id, { enabled }), 'Couldn’t change the connection')}
                    />
                )}
            </div>
            <Connection
                item={item}
                onSave={async (settings) => {
                    await updateIntegration(item.id, { settings })
                    await reload()
                }}
                onDelete={() => setDeleting(item)}
            />
            <ConfirmDialog
                open={deleting !== null}
                title={`${deleting?.legacy_linked ? 'Unlink' : 'Delete'} ${deleting?.name ?? 'connection'}?`}
                message={
                    deleting?.kind === 'whatsapp'
                        ? 'The agent stops answering on this number and its device keys are removed. Remove the linked device on the phone too.'
                        : 'The bot stops answering this agent. The bot itself is not touched.'
                }
                confirmLabel={deleting?.legacy_linked ? 'Unlink' : 'Delete connection'}
                onConfirm={() => {
                    const target = deleting
                    setDeleting(null)
                    if (target) void change(removeIntegration(agentId, target.id), 'Couldn’t remove the connection')
                }}
                onCancel={() => setDeleting(null)}
            />
        </div>
    )
}
