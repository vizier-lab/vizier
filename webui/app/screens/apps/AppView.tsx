// An app on screen (spec 072 frame F): the page in its own panel, and beside it the ordinary
// chat with the agent driving it, resizable and open or hidden. On a phone the app takes the
// screen and the chat comes up as a sheet.

import { AppHeader, AppSidebarHeader, IconButton, SlideOver, SplitInsets, TestingControl, focusMessageField } from '@vizier/design'
import { useEffect, useRef, useState } from 'react'
import { createPortal } from 'react-dom'
import type { AppDetail } from '../../api/endpoints/apps'
import { sideChannel } from '../../api/endpoints/chat'
import { pageTools, toolDefinitions } from '../../lib/apps/pageTools'
import { transport } from '../../api/transport'
import { registerClientCategory, registerTopicClientTools } from '../../lib/clientTools'
import { appToolRegistrations } from '../../lib/clientTools/apps'
import { setTopicNotes } from '../../lib/topicNotes'
import { relativeTime } from '../../lib/format'
import { read, write } from '../../lib/remember'
import { useMobile } from '../../lib/useMobile'
import { useApps } from '../../stores/apps'
import { topicKey } from '../../stores/connection'
import { toast } from '../../stores/toasts'
import { busy, useTurns, whenClosed } from '../../stores/turns'
import { ChatView, type ChatChrome } from '../chat/ChatView'
import { AppChatHeader } from './AppChatHeader'
import { AppMenu } from './AppMenu'
import { ExportApp } from './ExportApp'
import { ConnectionBanner } from '../shared/ConnectionBanner'
import { AppPage } from './AppPage'
import { useSidebarView } from './AppSidebarPane'
import { currentLabel } from '../../lib/apps/sidebar'
import { useAppSidebar } from '../../stores/appSidebar'
import { stopTest, useTestRuns } from '../../lib/apps/testRun'
import { DraftEmpty } from './DraftEmpty'
import { DuplicateApp } from './DuplicateApp'
import { NoDriver } from './NoDriver'
import { RemoveApp } from './RemoveApp'
import { NameAndIcon } from './NameAndIcon'
import { Tables } from './Tables'
import { useFirstMessage } from './useFirstMessage'
import { VersionHistory } from './VersionHistory'

const DEFAULT_WIDTH = 380
/** The rail, an app's sidebar, the least the page keeps and the gaps between them. */
const ROOM_FOR_SIDEBAR = 900
/** The least the chat beside the page takes. */
const CHAT_ROOM = 332
const widthKey = (appId: string) => `vizier.app.chatWidth.${appId}`
const openKey = (appId: string) => `vizier.app.chatOpen.${appId}`

type Props = {
    app: AppDetail
    topicId: string
    onNavigate: (topicId: string) => void
}

export function AppView({ app, topicId, onNavigate }: Props) {
    const mobile = useMobile()
    const update = useApps((s) => s.update)
    const driver = app.driver ?? null

    // The app holds its conversation open even while the chat is hidden or a phone's chat sheet
    // is away, so its tools stay offered.
    const driverId = driver?.agent_id
    useEffect(() => {
        if (!driverId) return
        void useTurns.getState().open(driverId, topicId, sideChannel(app.id))
        return () => useTurns.getState().close(driverId, topicId)
    }, [driverId, topicId, app.id])

    // Whether the conversation has the app's tools; `null` while they are being offered.
    const [offered, setOffered] = useState<{ key: string; ok: boolean }>()

    // While the app is open its conversation is offered the app's tools and the page's own, and
    // told what the app is now. Both are read again whenever the app changes.
    useEffect(() => {
        const desktop = transport.desktop
        if (!driverId || !desktop) return
        const key = topicKey(driverId, topicId)
        const page = pageTools(app.id)
        const pageRegistrations = toolDefinitions(app.manifest).map((definition) => ({
            definition,
            handle: (args: Record<string, unknown>) => page.call(definition.name, args),
        }))
        let stopped = false
        let undo: (() => void)[] = []
        let dropTools = () => {}
        const offer = async () => {
            const declared = await desktop.appTools(app.id)
            if (stopped) return
            undo.forEach((f) => f())
            dropTools()
            dropTools = registerTopicClientTools(key, [...appToolRegistrations(app.id, declared), ...pageRegistrations])
            undo = [
                registerClientCategory(declared.category),
                setTopicNotes(key, declared.notes),
            ]
            setOffered({ key, ok: true })
        }
        const failed = (e: unknown) => {
            console.warn('app: its tools could not be offered', e)
            if (!stopped) setOffered((held) => (held?.key === key && held.ok ? held : { key, ok: false }))
        }
        void offer().catch(failed)
        let unlisten: (() => void) | undefined
        void desktop
            .onAppsChanged((change) => {
                if (change.app_id === app.id) void offer().catch(failed)
            })
            .then((un) => (stopped ? un() : (unlisten = un)))
        return () => {
            stopped = true
            unlisten?.()
            undo.forEach((f) => f())
            // A turn still running keeps calling the app's tools after the app is left.
            whenClosed(driverId, topicId, dropTools)
        }
    }, [driverId, topicId, app.id, app.current_version]) // eslint-disable-line react-hooks/exhaustive-deps

    useFirstMessage({
        appId: app.id,
        agentId: driverId,
        topicId,
        offered: driverId && offered?.key === topicKey(driverId, topicId) ? offered.ok : null,
    })

    const [width, setWidth] = useState(() => read<number>(widthKey(app.id), DEFAULT_WIDTH))
    useEffect(() => setWidth(read<number>(widthKey(app.id), DEFAULT_WIDTH)), [app.id])
    const resize = (next: number) => {
        setWidth(next)
        write(widthKey(app.id), next)
    }

    const [chatOpen, setChatOpen] = useState(() => read<boolean>(openKey(app.id), true))
    const toggleChat = () => {
        const next = !chatOpen
        setChatOpen(next)
        write(openKey(app.id), next)
    }

    const [history, setHistory] = useState(false)
    const menuAnchor = useRef<HTMLSpanElement>(null)
    const [sheet, setSheet] = useState(false)
    // Which of the app menu's dialogs is open.
    const [dialog, setDialog] = useState<'rename' | 'data' | 'remove' | 'duplicate' | 'export' | 'export-data' | null>(null)
    const closeDialog = () => setDialog(null)
    useEffect(() => {
        setHistory(false)
        setDialog(null)
        setChatOpen(read<boolean>(openKey(app.id), true))
        // A draft starts in its chat.
        setSheet(app.draft)
    }, [app.id]) // eslint-disable-line react-hooks/exhaustive-deps

    const setLocked = (locked: boolean) =>
        void update(app.id, { locked }).catch((e: unknown) =>
            toast.error(locked ? "Couldn't lock the app" : "Couldn't unlock the app", e instanceof Error ? e.message : undefined)
        )

    const test = useTestRuns((s) => s.runs[app.id])
    // Each press mounts the page's frame again.
    const [reloads, setReloads] = useState(0)

    const building = useTurns((s) => !!driverId && busy(s.topics[topicKey(driverId, topicId)]))
    const subline = app.draft
        ? 'draft · nothing built yet'
        : `v${app.current_version} · ${app.locked ? 'locked' : `edited ${relativeTime(app.updated_at)}`}`

    // A draft opens with the composer ready (frame I).
    const side = useRef<HTMLDivElement>(null)
    useEffect(() => {
        if (!app.draft) return
        if (mobile ? !sheet : !chatOpen) return
        const frame = requestAnimationFrame(() => focusMessageField(side.current))
        return () => cancelAnimationFrame(frame)
    }, [app.draft, app.id, topicId, sheet, mobile, chatOpen])

    // The sidebar gives way first when the window can't hold it beside the page and the chat.
    const setCramped = useAppSidebar((s) => s.setCramped)
    useEffect(() => {
        const fit = () => setCramped(window.innerWidth < ROOM_FOR_SIDEBAR + (chatOpen ? CHAT_ROOM : 0))
        fit()
        window.addEventListener('resize', fit)
        return () => {
            window.removeEventListener('resize', fit)
            setCramped(false)
        }
    }, [chatOpen, setCramped])

    const sidebar = useSidebarView(app.id)
    const menuHost = useAppSidebar((s) => s.menuHost)
    const inSidebar = !mobile && sidebar.shown && !!menuHost
    const where = sidebar.description ? currentLabel(sidebar.description) : undefined
    const title = !where ? app.name : inSidebar ? where : `${app.name} · ${where}`

    const menu = (
        <AppMenu
            name={app.name}
            icon={app.icon}
            picture={app.picture}
            subline={subline}
            version={app.current_version}
            draft={app.draft}
            locked={app.locked}
            anchorRef={menuAnchor}
            onOpen={() => setHistory(false)}
            onRename={() => setDialog('rename')}
            onVersions={() => setHistory(true)}
            onData={() => setDialog('data')}
            onDuplicate={() => setDialog('duplicate')}
            onExport={() => setDialog('export')}
            onLock={() => setLocked(!app.locked)}
            onRemove={() => setDialog('remove')}
            trigger={
                inSidebar
                    ? ({ open, toggle }) => (
                          <AppSidebarHeader name={app.name} subline={subline} icon={app.icon} picture={app.picture} open={open} onClick={toggle} />
                      )
                    : undefined
            }
        />
    )

    const panel = (
        <div className="relative flex min-h-0 min-w-0 flex-1 flex-col">
            <AppHeader name={title}>
                {test && (
                    <TestingControl
                        label={mobile ? 'Testing' : test.test.staged ? 'Testing a change' : `Testing v${test.test.version}`}
                        title={`${driver?.name ?? 'The agent'} is testing on a copy of your data. Nothing here is saved.`}
                        onStop={() => stopTest(app.id)}
                    />
                )}
                {app.draft && <IconButton variant="ghost" icon="pencil" aria-label="Name and icon" title="Name and icon" onClick={() => setDialog('rename')} />}
                {!app.draft && !test && (
                    <IconButton variant="ghost" icon="refresh" aria-label="Reload app" title="Reload app" onClick={() => setReloads((n) => n + 1)} />
                )}
                {mobile ? (
                    <IconButton
                        variant="ghost"
                        icon="chat"
                        aria-label={driver ? `Chat with ${driver.name}` : 'Chat'}
                        title={driver ? `Chat with ${driver.name}` : 'Chat'}
                        onClick={() => setSheet(true)}
                    />
                ) : (
                    <IconButton
                        variant="ghost"
                        icon="chat"
                        aria-label={chatOpen ? 'Hide chat' : 'Show chat'}
                        title={chatOpen ? 'Hide chat' : 'Show chat'}
                        selected={chatOpen}
                        onClick={toggleChat}
                    />
                )}
                {!inSidebar && menu}
            </AppHeader>
            {inSidebar && createPortal(menu, menuHost)}
            {!mobile && <ConnectionBanner />}
            <VersionHistory
                appId={app.id}
                current={app.current_version}
                anchor={menuAnchor}
                open={history}
                onClose={() => setHistory(false)}
            />
            <NameAndIcon app={app} open={dialog === 'rename'} onClose={closeDialog} />
            <RemoveApp app={app} open={dialog === 'remove'} onClose={closeDialog} onExport={() => setDialog('export-data')} />
            <DuplicateApp app={app} open={dialog === 'duplicate'} onClose={closeDialog} />
            <ExportApp app={app} open={dialog === 'export' || dialog === 'export-data'} data={dialog === 'export-data'} onClose={closeDialog} />
            <Tables app={app} open={dialog === 'data'} onClose={closeDialog} />
            {app.draft ? <DraftEmpty driverName={driver?.name} building={building} /> : <AppPage app={app} topicId={topicId} reloads={reloads} />}
        </div>
    )

    const chrome: ChatChrome = {
        placeholder: app.draft
            ? 'Describe the app you want…'
            : app.locked
              ? `Ask ${driver?.name} about this app…`
              : `Ask ${driver?.name} to change this app…`,
        greeting: app.draft ? `New app with ${driver?.name}` : undefined,
        greetingMeta: app.draft ? 'Nothing built yet' : undefined,
    }

    const chat = driver ? (
        <div ref={side} className="flex min-h-0 flex-1 flex-col">
            <ChatView
                key={`${app.id}:${driver.agent_id}`}
                held
                agentId={driver.agent_id}
                channel={sideChannel(app.id)}
                topicId={topicId}
                onNavigate={onNavigate}
                chrome={chrome}
                header={(held) => (
                    <AppChatHeader
                        appId={app.id}
                        driver={driver}
                        draft={app.draft}
                        topicId={topicId}
                        title={held.title}
                        empty={held.empty}
                        onDelete={held.remove}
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
            sideOpen={chatOpen}
            side={chat}
        >
            {panel}
        </SplitInsets>
    )
}
