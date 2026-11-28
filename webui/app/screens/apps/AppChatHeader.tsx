// The top of an app's chat (spec 071 frames I and J): the conversation's name, which opens the
// app's list, over the agent driving the app; then a new conversation and the bell. A draft has
// nothing to list yet, so it shows only its driver.

import { Icon, IconButton, Sigil } from '@vizier/design'
import { nanoid } from 'nanoid'
import { useRef, useState } from 'react'
import type { AppDriver } from '../../api/endpoints/apps'
import { assetSrc } from '../../lib/fileUrls'
import { useAgents } from '../../stores/agents'
import { NotificationsBell } from '../shared/NotificationsBell'
import { AppConversations } from './AppConversations'

type Props = {
    appId: string
    driver: AppDriver
    draft: boolean
    topicId: string
    title: string
    onNavigate: (topicId: string) => void
    /** A phone's bar already carries the bell. */
    bell?: boolean
}

export function AppChatHeader({ appId, driver, draft, topicId, title, onNavigate, bell = true }: Props) {
    const [open, setOpen] = useState(false)
    const anchor = useRef<HTMLDivElement>(null)
    const image = useAgents((s) => assetSrc(s.agents.find((a) => a.agent_id === driver.agent_id)?.avatar_url))
    const fresh = () => onNavigate(nanoid(10))

    return (
        <header className="flex h-68 shrink-0 items-center gap-8 border-b border-border px-16">
            {draft ? (
                <div className="flex min-w-0 flex-1 items-center gap-10">
                    <Sigil size="sm" agentId={driver.agent_id} image={image} />
                    <span className="flex min-w-0 flex-col gap-2">
                        <span className="truncate type-ui-medium text-fg">{driver.name}</span>
                        <span className="truncate type-mono-xs text-faint">drives this app</span>
                    </span>
                </div>
            ) : (
                <div ref={anchor} className="flex min-w-0 flex-1 flex-col items-start gap-4">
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
                    <span className="flex max-w-full items-center gap-6">
                        <Sigil size="xs" agentId={driver.agent_id} image={image} />
                        <span className="truncate type-mono-xs text-faint">{driver.name}</span>
                    </span>
                </div>
            )}
            {!draft && <IconButton icon="plus" aria-label="New conversation" onClick={fresh} />}
            {bell && <NotificationsBell />}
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
        </header>
    )
}
