// An app on screen (spec 071 frame F): the page in its own panel, and beside it the ordinary
// chat with the agent driving it, resizable. On a phone the app takes the screen and the chat
// comes up as a sheet.

import { AppHeader, Icon, IconButton, SlideOver, SplitInsets } from '@vizier/design'
import { useEffect, useRef, useState } from 'react'
import type { AppDetail } from '../../api/endpoints/apps'
import { pageTools, toolDefinitions } from '../../lib/apps/pageTools'
import { registerTopicClientTools } from '../../lib/clientTools'
import { relativeTime } from '../../lib/format'
import { read, write } from '../../lib/remember'
import { useMobile } from '../../lib/useMobile'
import { useApps } from '../../stores/apps'
import { topicKey } from '../../stores/connection'
import { toast } from '../../stores/toasts'
import { useTurns } from '../../stores/turns'
import { ChatView, type ChatChrome } from '../chat/ChatView'
import { AppChatHeader } from './AppChatHeader'
import { AppMenu } from './AppMenu'
import { AppPage } from './AppPage'
import { DraftEmpty } from './DraftEmpty'
import { NoDriver } from './NoDriver'
import { RemoveApp } from './RemoveApp'
import { RenameApp } from './RenameApp'
import { Tables } from './Tables'
import { VersionHistory } from './VersionHistory'

const DEFAULT_WIDTH = 380
const widthKey = (appId: string) => `vizier.app.chatWidth.${appId}`

type Props = {
    app: AppDetail
    topicId: string
    onNavigate: (topicId: string) => void
}

export function AppView({ app, topicId, onNavigate }: Props) {
    const mobile = useMobile()
    const update = useApps((s) => s.update)
    const driver = app.driver ?? null
    const channel = app.conversations.channel_id

    // The conversation's socket carries the app's live updates, so the app holds it open even
    // while a phone's chat sheet is away.
    const driverId = driver?.agent_id
    useEffect(() => {
        if (!driverId) return
        void useTurns.getState().open(driverId, topicId, channel)
        return () => useTurns.getState().close(driverId, topicId)
    }, [driverId, topicId, channel])

    // The page's tools are offered on this conversation while the app is open (FR-033).
    useEffect(() => {
        if (!driverId) return
        const tools = pageTools(app.id)
        return registerTopicClientTools(
            topicKey(driverId, topicId),
            toolDefinitions(app.manifest).map((definition) => ({
                definition,
                handle: (args) => tools.call(definition.name, args),
            }))
        )
    }, [driverId, topicId, app.id, app.current_version]) // eslint-disable-line react-hooks/exhaustive-deps

    const [width, setWidth] = useState(() => read<number>(widthKey(app.id), DEFAULT_WIDTH))
    useEffect(() => setWidth(read<number>(widthKey(app.id), DEFAULT_WIDTH)), [app.id])
    const resize = (next: number) => {
        setWidth(next)
        write(widthKey(app.id), next)
    }

    const [history, setHistory] = useState(false)
    const historyButton = useRef<HTMLSpanElement>(null)
    const [sheet, setSheet] = useState(false)
    // Which of the app menu's dialogs is open.
    const [dialog, setDialog] = useState<'rename' | 'data' | 'remove' | null>(null)
    const closeDialog = () => setDialog(null)
    useEffect(() => {
        setHistory(false)
        setDialog(null)
        // A draft starts in its chat.
        setSheet(app.draft)
    }, [app.id]) // eslint-disable-line react-hooks/exhaustive-deps

    const setLocked = (locked: boolean) =>
        void update(app.id, { locked }).catch((e: unknown) =>
            toast.error(locked ? "Couldn't lock the app" : "Couldn't unlock the app", e instanceof Error ? e.message : undefined)
        )

    // A draft opens with the composer ready (frame I).
    const side = useRef<HTMLDivElement>(null)
    useEffect(() => {
        if (!app.draft) return
        const frame = requestAnimationFrame(() => side.current?.querySelector('textarea')?.focus())
        return () => cancelAnimationFrame(frame)
    }, [app.draft, app.id, topicId, sheet])

    const panel = (
        <>
            <AppHeader
                name={app.name}
                icon={app.icon}
                draft={app.draft}
                subline={
                    app.draft
                        ? 'draft · nothing built yet'
                        : `v${app.current_version} · ${app.locked ? 'locked' : `edited ${relativeTime(app.updated_at)}`}`
                }
                lock={app.draft ? undefined : { locked: app.locked, onToggle: () => setLocked(!app.locked) }}
                history={app.draft ? undefined : { open: history, onToggle: () => setHistory((o) => !o) }}
                historyRef={historyButton}
                menu={
                    <AppMenu
                        draft={app.draft}
                        onRename={() => setDialog('rename')}
                        onData={() => setDialog('data')}
                        onRemove={() => setDialog('remove')}
                    />
                }
                actions={
                    mobile ? (
                        <IconButton icon="chat" aria-label={driver ? `Chat with ${driver.name}` : 'Chat'} onClick={() => setSheet(true)} />
                    ) : undefined
                }
            />
            <VersionHistory
                appId={app.id}
                current={app.current_version}
                anchor={historyButton}
                open={history}
                onClose={() => setHistory(false)}
            />
            <RenameApp app={app} open={dialog === 'rename'} onClose={closeDialog} />
            <RemoveApp app={app} open={dialog === 'remove'} onClose={closeDialog} />
            <Tables app={app} open={dialog === 'data'} onClose={closeDialog} />
            {app.draft ? <DraftEmpty driverName={driver?.name} /> : <AppPage app={app} topicId={topicId} />}
        </>
    )

    const chrome: ChatChrome = {
        placeholder: app.draft
            ? 'Describe the app you want…'
            : app.locked
              ? `Ask ${driver?.name} about this app…`
              : `Ask ${driver?.name} to change this app…`,
        greeting: app.draft ? `New app with ${driver?.name}` : undefined,
        greetingMeta: app.draft ? 'Nothing built yet' : undefined,
        note: app.locked ? (
            <div className="flex items-center gap-8 rounded-md border border-border bg-panel px-10 py-6">
                <Icon name="lock" size={13} tone="muted" />
                <span className="min-w-0 flex-1 truncate type-small text-muted">Locked · {driver?.name} can use it, not change it</span>
                <button type="button" onClick={() => setLocked(false)} className="shrink-0 rounded-sm type-small-medium text-fg underline underline-offset-2">
                    Unlock
                </button>
            </div>
        ) : undefined,
    }

    const chat = driver ? (
        <div ref={side} className="flex min-h-0 flex-1 flex-col">
            <ChatView
                key={`${app.id}:${driver.agent_id}`}
                held
                agentId={driver.agent_id}
                channel={channel}
                topicId={topicId}
                onNavigate={onNavigate}
                chrome={chrome}
                header={(held) => (
                    <AppChatHeader
                        appId={app.id}
                        appName={app.name}
                        driver={driver}
                        missing={app.report.gaps.length}
                        draft={app.draft}
                        topicId={topicId}
                        title={held.title}
                        onNavigate={onNavigate}
                        bell={!mobile}
                    />
                )}
            />
        </div>
    ) : (
        <NoDriver app={app} bell={!mobile} />
    )

    if (mobile) {
        return (
            <div className="flex min-h-0 flex-1 flex-col">
                {panel}
                <SlideOver open={sheet} side="bottom" title={driver ? `Chat with ${driver.name}` : 'Chat'} onClose={() => setSheet(false)}>
                    <div className="flex h-[75dvh] min-h-0 flex-col">{chat}</div>
                </SlideOver>
            </div>
        )
    }

    return (
        <SplitInsets
            mainLabel={app.name}
            sideLabel={driver ? `Chat with ${driver.name}` : 'Chat'}
            sideWidth={width}
            onSideWidthChange={resize}
            handleLabel="Resize the chat"
            side={chat}
        >
            {panel}
        </SplitInsets>
    )
}
