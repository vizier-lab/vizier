// A conversation that was an app's and is the agent's ordinary chat now, on the channel it
// always had, saying where it came from (spec 071 frame S): the app was removed (FR-034), or
// another agent drives it since (FR-012).

import { EmptyState, Icon, type IconName } from '@vizier/design'
import { useCallback, useEffect, useState } from 'react'
import { useNavigate } from 'react-router'
import { appChannel, getApp, removedApp } from '../../api/endpoints/apps'
import { ApiError } from '../../api/client'
import { useAgents } from '../../stores/agents'
import { ChatView } from '../chat/ChatView'

type Props = {
    agentId: string
    appId: string
    topicId: string
}

/** Why the conversation is no longer beside its app. */
type Left = { removed: true; name: string } | { removed: false; name: string; driver: string | null }

/** What happened to the app, or `null` when this agent drives it still. */
async function leftOf(appId: string, agentId: string): Promise<Left | null> {
    try {
        const app = await getApp(appId)
        if (app.driver?.agent_id === agentId) return null
        return { removed: false, name: app.name, driver: app.driver?.name ?? null }
    } catch (e) {
        if (!(e instanceof ApiError && e.status === 404)) throw e
    }
    return { removed: true, name: (await removedApp(appId)).name }
}

export function OutsideAppChat({ agentId, appId, topicId }: Props) {
    const navigate = useNavigate()
    const agentName = useAgents((s) => s.agents.find((a) => a.agent_id === agentId)?.name) ?? agentId
    const key = `${appId}:${agentId}`
    const [held, setHeld] = useState<{ key: string; left?: Left; failed?: string }>({ key })

    useEffect(() => {
        let alive = true
        setHeld({ key })
        // The app's own page: still this agent's, or not an app of this person's at all.
        const toApp = () => navigate(`/apps/${appId}/${topicId}`, { replace: true })
        leftOf(appId, agentId).then(
            (left) => {
                if (!alive) return
                if (left) setHeld({ key, left })
                else toApp()
            },
            (e: unknown) => {
                if (!alive) return
                if (e instanceof ApiError && e.status === 404) toApp()
                else setHeld({ key, failed: e instanceof Error ? e.message : String(e) })
            }
        )
        return () => {
            alive = false
        }
    }, [key]) // eslint-disable-line react-hooks/exhaustive-deps

    // A new conversation is an ordinary one: nothing more is said on the app's channel.
    const open = useCallback((next: string) => navigate(`/${agentId}/chat/${next}`), [agentId, navigate])

    const now = held.key === key ? held : { key }
    if (now.failed)
        return (
            <div className="grid flex-1 place-items-center">
                <EmptyState kind="error" title="Couldn't open this conversation" message={now.failed} />
            </div>
        )
    const left = now.left
    if (!left) return <div aria-busy="true" className="flex-1" />
    const icon: IconName = left.removed ? 'trash' : 'app-window'
    return (
        <ChatView
            agentId={agentId}
            channel={appChannel(appId)}
            topicId={topicId}
            onNavigate={open}
            chrome={{
                meta: left.removed ? `webui · from ${left.name}, a removed app` : `webui · from ${left.name}`,
                unshareable: true,
                note: (
                    <div className="flex items-center gap-8 rounded-md border border-border bg-panel px-10 py-6">
                        <Icon name={icon} size={13} tone="muted" />
                        <span className="min-w-0 flex-1 type-small text-muted">
                            {left.removed
                                ? `${left.name} was removed, so this is now an ordinary conversation with ${agentName}.`
                                : `${left.driver ? `${left.name} is driven by ${left.driver} now` : `${left.name} has no driver now`}, so this is an ordinary conversation with ${agentName}.`}
                        </span>
                        {!left.removed && (
                            <button
                                type="button"
                                onClick={() => navigate(`/apps/${appId}`)}
                                className="shrink-0 cursor-pointer rounded-sm type-small-medium text-fg underline underline-offset-2"
                            >
                                Open app
                            </button>
                        )}
                    </div>
                ),
            }}
        />
    )
}
