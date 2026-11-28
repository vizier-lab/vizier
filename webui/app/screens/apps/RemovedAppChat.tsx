// A conversation of a removed app (spec 071 frame S, FR-034): the agent's ordinary chat, still on
// the channel it always had, saying where it came from.

import { EmptyState, Icon } from '@vizier/design'
import { useCallback, useEffect, useState } from 'react'
import { useNavigate } from 'react-router'
import { appChannel, removedApp } from '../../api/endpoints/apps'
import { ApiError } from '../../api/client'
import { useAgents } from '../../stores/agents'
import { ChatView } from '../chat/ChatView'

type Props = {
    agentId: string
    appId: string
    topicId: string
}

export function RemovedAppChat({ agentId, appId, topicId }: Props) {
    const navigate = useNavigate()
    const agentName = useAgents((s) => s.agents.find((a) => a.agent_id === agentId)?.name) ?? agentId
    const [was, setWas] = useState<{ appId: string; name?: string; failed?: string }>({ appId })

    useEffect(() => {
        let alive = true
        setWas({ appId })
        removedApp(appId).then(
            (app) => alive && setWas({ appId, name: app.name }),
            (e: unknown) => {
                if (!alive) return
                // Not a removed app of this person's: the app's own page says what it is.
                if (e instanceof ApiError && e.status === 404) navigate(`/apps/${appId}/${topicId}`, { replace: true })
                else setWas({ appId, failed: e instanceof Error ? e.message : String(e) })
            }
        )
        return () => {
            alive = false
        }
    }, [appId]) // eslint-disable-line react-hooks/exhaustive-deps

    // A new conversation is an ordinary one: nothing more is said on a removed app's channel.
    const open = useCallback((next: string) => navigate(`/${agentId}/chat/${next}`), [agentId, navigate])

    const held = was.appId === appId ? was : { appId }
    if (held.failed)
        return (
            <div className="grid flex-1 place-items-center">
                <EmptyState kind="error" title="Couldn't open this conversation" message={held.failed} />
            </div>
        )
    if (held.name === undefined) return <div aria-busy="true" className="flex-1" />
    return (
        <ChatView
            agentId={agentId}
            channel={appChannel(appId)}
            topicId={topicId}
            onNavigate={open}
            chrome={{
                meta: `webui · from ${held.name}, a removed app`,
                unshareable: true,
                note: (
                    <div className="flex items-center gap-8 rounded-md border border-border bg-panel px-10 py-6">
                        <Icon name="trash" size={13} tone="muted" />
                        <span className="min-w-0 flex-1 type-small text-muted">
                            {held.name} was removed, so this is now an ordinary conversation with {agentName}.
                        </span>
                    </div>
                ),
            }}
        />
    )
}
