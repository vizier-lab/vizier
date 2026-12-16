// The top of an app's chat (spec 072 frames I and J): the conversation's name, which opens the
// app's list, over the agent driving the app, which opens the driver picker; then a new
// conversation and the bell. A draft has nothing to list yet, so it shows only its driver.

import { Icon, IconButton, PageBar, Sigil } from '@vizier/design'
import { nanoid } from 'nanoid'
import { useRef, useState } from 'react'
import type { AppDriver } from '../../api/endpoints/apps'
import { assetSrc } from '../../lib/fileUrls'
import { useAgents } from '../../stores/agents'
import { NotificationsBell } from '../shared/NotificationsBell'
import { AppConversations } from './AppConversations'
import { AppDrivers } from './AppDrivers'

type Props = {
    appId: string
    appName: string
    driver: AppDriver
    /** How many things the app needs that the driver lacks. */
    missing: number
    draft: boolean
    topicId: string
    title: string
    onNavigate: (topicId: string) => void
    /** A phone's bar already carries the bell. */
    bell?: boolean
}

export function AppChatHeader({
    appId,
    appName,
    driver,
    missing,
    draft,
    topicId,
    title,
    onNavigate,
    bell = true,
}: Props) {
    const [open, setOpen] = useState(false)
    const [choosing, setChoosing] = useState(false)
    const anchor = useRef<HTMLDivElement>(null)
    const driverLine = useRef<HTMLDivElement>(null)
    const image = useAgents((s) => assetSrc(s.agents.find((a) => a.agent_id === driver.agent_id)?.avatar_url))
    const fresh = () => onNavigate(nanoid(10))

    return (
        <header>
            <PageBar
                className="sm:px-16"
                actions={
                    (!draft || bell) && (
                        <>
                            {!draft && <IconButton variant="ghost" icon="plus" aria-label="New conversation" onClick={fresh} />}
                            {bell && <NotificationsBell />}
                        </>
                    )
                }
            >
                {draft ? (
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
                                        <span className="truncate type-ui-medium text-fg">{driver.name}</span>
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
                                <span className="truncate type-mono-xs text-faint">{driver.name}</span>
                                {missing > 0 && <span className="shrink-0 type-mono-xs text-retrying">missing {missing}</span>}
                                <Icon name="chevron-down" size={12} tone="muted" />
                            </button>
                        </div>
                    </div>
                )}
                {choosing && (
                    <AppDrivers appId={appId} appName={appName} anchor={driverLine} onClose={() => setChoosing(false)} />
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
