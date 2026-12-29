// The top of an app's chat (spec 072 frames I and J): the conversation's name, which opens the
// app's list, over the agent driving the app, which opens the driver picker; then a new
// conversation and the bell. A draft with nothing to switch to shows only its driver.

import { newTopicId } from '../../lib/newTopic'
import { Icon, IconButton, PageBar, Sigil } from '@vizier/design'
import { useRef, useState } from 'react'
import type { AppDriver } from '../../api/endpoints/apps'
import { assetSrc } from '../../lib/fileUrls'
import { useAgents } from '../../stores/agents'
import { useApps } from '../../stores/apps'
import { NotificationsBell } from '../shared/NotificationsBell'
import { AppConversations } from './AppConversations'
import { AppDrivers } from './AppDrivers'

type Props = {
    appId: string
    driver: AppDriver
    draft: boolean
    topicId: string
    title: string
    /** Nothing said in this conversation yet, so there is nothing to leave or delete. */
    empty: boolean
    onDelete: () => void
    onNavigate: (topicId: string) => void
    /** A phone's bar already carries the bell. */
    bell?: boolean
}

export function AppChatHeader({
    appId,
    driver,
    draft,
    topicId,
    title,
    empty,
    onDelete,
    onNavigate,
    bell = true,
}: Props) {
    const [open, setOpen] = useState(false)
    const [choosing, setChoosing] = useState(false)
    const anchor = useRef<HTMLDivElement>(null)
    const driverLine = useRef<HTMLDivElement>(null)
    const image = useAgents((s) => assetSrc(s.agents.find((a) => a.agent_id === driver.agent_id)?.avatar_url))
    const others = useApps((s) =>
        s.details[appId]?.conversations.topics.some((t) => t.agent_id === driver.agent_id && t.topic_id !== topicId)
    )
    const listed = !draft || !empty || !!others
    const fresh = () => onNavigate(newTopicId())

    return (
        <header>
            <PageBar
                className="sm:px-16"
                actions={
                    (listed || bell) && (
                        <>
                            {!empty && <IconButton variant="ghost" icon="trash" aria-label="Delete conversation" onClick={onDelete} />}
                            {listed && <IconButton variant="ghost" icon="plus" aria-label="New conversation" onClick={fresh} />}
                            {bell && <NotificationsBell />}
                        </>
                    )
                }
            >
                {!listed ? (
                    <div className="flex min-w-0 flex-1">
                        <div ref={driverLine} className="min-w-0">
                            <button
                                type="button"
                                aria-haspopup="dialog"
                                aria-expanded={choosing}
                                onClick={() => setChoosing((o) => !o)}
                                className="flex max-w-full cursor-pointer items-center gap-10 rounded-md p-6 text-left hover:bg-raised"
                            >
                                <Sigil size="sm" agentId={driver.agent_id} image={image} />
                                <span className="flex min-w-0 flex-col gap-2">
                                    <span className="flex items-center gap-6">
                                        <span data-agent={driver.agent_id} className="truncate type-ui-medium text-fg">{driver.name}</span>
                                        <Icon name="chevron-down" size={14} tone="muted" />
                                    </span>
                                    <span className="truncate type-mono-xs text-faint">drives this app</span>
                                </span>
                            </button>
                        </div>
                    </div>
                ) : (
                    <div ref={anchor} className="flex min-w-0 flex-1 flex-col items-start gap-2">
                        <button
                            type="button"
                            aria-haspopup="menu"
                            aria-expanded={open}
                            onClick={() => setOpen((o) => !o)}
                            className="flex max-w-full items-center gap-6 rounded-sm text-left"
                        >
                            <span className="truncate type-heading text-fg">{title}</span>
                            <Icon name="chevron-down" size={14} tone="muted" />
                        </button>
                        <div ref={driverLine} className="max-w-full">
                            <button
                                type="button"
                                aria-haspopup="dialog"
                                aria-expanded={choosing}
                                aria-label={`Driver: ${driver.name}`}
                                onClick={() => setChoosing((o) => !o)}
                                className="flex max-w-full cursor-pointer items-center gap-6 rounded-sm text-left"
                            >
                                <Sigil size="xs" agentId={driver.agent_id} image={image} />
                                <span data-agent={driver.agent_id} className="truncate type-mono-xs text-faint">{driver.name}</span>
                                <Icon name="chevron-down" size={12} tone="muted" />
                            </button>
                        </div>
                    </div>
                )}
                {choosing && (
                    <AppDrivers appId={appId} anchor={driverLine} onClose={() => setChoosing(false)} />
                )}
                {open && (
                    <AppConversations
                        appId={appId}
                        driver={driver}
                        current={topicId}
                        anchor={anchor}
                        onSelect={onNavigate}
                        onNew={fresh}
                        onClose={() => setOpen(false)}
                    />
                )}
            </PageBar>
        </header>
    )
}
