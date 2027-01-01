import { isNewTopic, newTopicId, topicUsed } from '../../lib/newTopic'
import { DeleteConversation, type DeleteTarget } from './DeleteConversation'
import { Button, HostLine, IconButton, PageCrown, focusMessageField, type SkillMenuItem } from '@vizier/design'
import { nanoid } from 'nanoid'
import { type CSSProperties, type ReactNode, useCallback, useEffect, useMemo, useRef, useState } from 'react'
import { agentState, getAgent } from '../../api/endpoints/agents'
import { CHANNEL, listTopics, restartAgent } from '../../api/endpoints/chat'
import type { Topic, Turn } from '../../api/frames'
import type { ClientCallView } from '../../api/frames'
import { emptyTopic } from '../../lib/frames'
import { useHeight } from '../../lib/useHeight'
import { useMobile } from '../../lib/useMobile'
import { greeting } from '../../lib/greetings'
import { requestText } from '../../lib/messages'
import { ConversationHeader } from './ConversationHeader'
import { AgentStateBanner } from './AgentStateBanner'
import { renderClientCalls, renderTrailCalls } from './ClientCalls'
import { renderQuestions } from './Questions'
import { renderPages } from './UiPages'
import { SensitiveAskDialog } from '../../components/questions/SensitiveAskDialog'
import { ConnectionBanner } from '../shared/ConnectionBanner'
import { PageBackdrop } from '../shared/PageBackdrop'
import { TopOverlay } from '../shared/TopOverlay'
import { Composer, type ComposerMentions } from './Composer'
import { SideChatPanel, useSideAsk } from './SideChatPanel'
import { ErrorNotice, unsentMessage } from './ErrorNotice'
import { MessageList } from './MessageList'
import { useLocation, useNavigate } from 'react-router'
import { useJump } from './useJump'
import { useRecordRecent } from '../search/useRecordRecent'
import { useRunningWork } from './useRunningWork'
import { useCompanionToggle } from './useCompanionToggle'
import { useRemoteToggle } from './useRemoteToggle'
import { promoteTopicFile } from '../../api/endpoints/artifacts'
import { PromotionContext } from '../shared/filePromotion'
import { ReferringContext } from '../shared/references'
import { OpenWork } from './openWork'
import { useCallNote } from './SpeechParts'
import { useAgentVoice } from './useAgentVoice'
import { useModelNames } from '../../lib/modelNames'
import { useLiveVoice } from './useLiveVoice'
import { LiveCallRow } from './LiveCallRow'
import { ModelOverridePicker } from './ModelOverridePicker'
import type { Reference } from '../../lib/references'
import { readChatChoice, writeChatChoice, type ChatChoice } from '../../lib/modelOverride'
import type { SessionFileRecord } from '../../api/frames'
import { useAction } from '../../stores/actions'
import { useAgents } from '../../stores/agents'
import { assetSrc } from '../../lib/fileUrls'
import { topicKey, useConnection } from '../../stores/connection'
import { useRemote } from '../../stores/remote'
import { useSession } from '../../stores/session'
import { toast } from '../../stores/toasts'
import { canManageArtifacts, useAgentAllows } from '../../lib/access'
import { useTurns } from '../../stores/turns'
import { draftKey, useDrafts } from '../../stores/chatDrafts'
import { handoff } from '../../stores/handoff'
import { usePin } from './usePin'
import { conversationTitle, UNTITLED } from '../../lib/conversations'
import { hostWords } from '../../lib/remoteWords'

const EMPTY = emptyTopic()

/** Below this width a chat takes its compact spacing, such as beside an app's page. */
const NARROW_CHAT = 560

/** What a host adds around the ordinary chat (an app's panel, spec 072). */
export type ChatChrome = {
    /** The composer's placeholder, in place of "Message <agent> …". */
    placeholder?: string
    /** A note above the composer, e.g. that the conversation's app was removed. */
    note?: ReactNode
    /** Why nothing can be sent here, e.g. the app has no driver. */
    disabledReason?: string
    /** What an empty conversation opens with, and the line under it. */
    greeting?: string
    greetingMeta?: string
    /** The header's second line, such as where a conversation from elsewhere comes from. */
    meta?: string
    /** No sharing: a snapshot reads the agent's own channel, and this one is on another. */
    unshareable?: boolean
    /** Under what an empty conversation opens with. */
    greetingAction?: ReactNode
    /** Banners of the host's own, under the header. */
    below?: ReactNode
    /** After the messages: what waits for the person. */
    tail?: ReactNode
    /** Stands over the messages, between the header and the composer, which both stay. The messages keep their place under it. */
    surface?: ReactNode
    /** Under a stretch of the agent's work: what there is to say of the calls it made there. */
    callNote?: (calls: ClientCallView[]) => ReactNode
    /** More for the slash menu, and what `@` offers. */
    skills?: SkillMenuItem[]
    mentions?: ComposerMentions
}

/** What a custom header knows about the conversation on screen. */
export type ChatHeaderContext = {
    title: string
    topics: Topic[]
    /** A turn is running or waiting in this conversation. */
    busy: boolean
    /** No messages yet. */
    empty: boolean
    /** Asks, then deletes the conversation on screen. */
    remove: () => void
}

export type ChatViewProps = {
    agentId: string
    /** The wire channel: the WebUI's own or `app__<id>`. */
    channel?: string
    topicId?: string
    /** Replaces the conversation header (an app draws its own). */
    header?: (chat: ChatHeaderContext) => ReactNode
    /** Opens another conversation on the same channel: a new one, or one left after a delete. */
    onNavigate: (topicId: string) => void
    /** The conversation on screen was deleted; `onNavigate` follows with a new one. */
    onDeleted?: (topicId: string) => void
    chrome?: ChatChrome
    /** The host opens and closes the conversation, so it stays open while this screen is away. */
    held?: boolean
}

/**
 * The ordinary conversation: header, messages, composer and everything that rides on them. Every
 * chat surface mounts this one screen, so whatever chat gains, they all gain.
 */
export function ChatView({ agentId, channel: channelProp, topicId, header, onNavigate, onDeleted, chrome, held = false }: ChatViewProps) {
    const channel = channelProp ?? CHANNEL
    const agents = useAgents((s) => s.agents)
    const health = useAgents((s) => s.health[agentId])
    const modelNames = useModelNames(health?.model?.provider, health?.model?.model)
    const setup = useAgents((s) => s.setups[agentId])
    const samples = useAgents((s) => s.samples[agentId])
    const agent = agents.find((a) => a.agent_id === agentId)
    const agentName = agent?.name ?? agentId
    const agentImage = assetSrc(agent?.avatar_url)

    const voice = useAgentVoice(agentId)

    const [topics, setTopics] = useState<Topic[]>([])
    const userId = useSession((s) => s.user?.user_id)
    const canOverrideModel = useAgentAllows(agentId, 'override_model')
    const canEditConfig = useAgentAllows(agentId, 'edit_config')
    const stoppedChat = agent?.stopped_work?.find((w) => w.work === 'chat')
    const preferenceKey = useMemo(() => userId && topicId ? {
        userId,
        agentId,
        channelId: channel,
        topicId,
    } : null, [userId, agentId, channel, topicId])
    const draft = userId && topicId ? draftKey(userId, agentId, channel, topicId) : undefined
    const [chatChoice, setChatChoice] = useState<ChatChoice | null>(null)
    const [modelChoiceAvailable, setModelChoiceAvailable] = useState(true)
    useEffect(() => {
        setChatChoice(preferenceKey ? readChatChoice(preferenceKey) : null)
    }, [preferenceKey])
    const changeChatChoice = useCallback((choice: ChatChoice | null) => {
        setChatChoice(choice)
        if (preferenceKey) writeChatChoice(preferenceKey, choice)
    }, [preferenceKey])
    // What the person may choose for this chat, typed or spoken.
    const choice = canOverrideModel && channel && userId ? chatChoice : null
    const call = useLiveVoice({
        agentId,
        topicId,
        voice,
        message: { draft, choice },
    })
    const callNote = useCallNote(agentId, agentName, voice, call)
    const onCall = !!call.state && call.state !== 'ended' && call.state !== 'failed'
    // Stable, so the panel's Escape listener is not re-bound on every render.
    const closeSideChat = useCallback(() => setSideChat((s) => (s.open ? { ...s, open: false } : s)), [])
    const composerBox = useRef<HTMLDivElement>(null)
    // The message list's scroll bar narrows its column; the composer below it does not scroll.
    const [scrollbarWidth, setScrollbarWidth] = useState(0)
    const [scrolled, setScrolled] = useState(false)
    const [composerHeight, setComposerHeight] = useState(120)
    // The composer spans the chat, so its width says when the chat is a narrow panel.
    const [narrow, setNarrow] = useState(false)
    const mobile = useMobile()
    // The header floats over the messages, with any banner under it. An app's chat on a phone is a
    // sheet with a bar of its own, so there the header keeps its row.
    const [topBox, topHeight] = useHeight(56)
    const [barBox, barHeight] = useHeight(56)
    const stillTop = mobile && !!header
    useEffect(() => {
        const el = composerBox.current
        if (!el) return
        const ro = new ResizeObserver(() => {
            // What is open inside the box covers the messages, so it doesn't move them.
            setComposerHeight(el.offsetHeight - (el.querySelector<HTMLElement>('[data-composer-panel]')?.offsetHeight ?? 0))
            setNarrow(el.offsetWidth > 0 && el.offsetWidth < NARROW_CHAT)
        })
        ro.observe(el)
        return () => ro.disconnect()
    }, [])
    // `/btw` panel. The id changes per invocation, so a second /btw while it is open starts fresh.
    const [sideChat, setSideChat] = useState<{ open: boolean; id: string; question?: string }>({ open: false, id: '' })
    // A side chat belongs to the conversation it was opened on.
    useEffect(() => setSideChat((s) => (s.open ? { ...s, open: false } : s)), [agentId, topicId])
    // A worker opened from its row in the chat, shown in the panel above the composer.
    const [openedWork, setOpenedWork] = useState<string | null>(null)
    const closeOpenedWork = useCallback(() => setOpenedWork(null), [])
    useEffect(() => setOpenedWork(null), [agentId, topicId])

    useEffect(() => {
        let alive = true
        listTopics(agentId, channel)
            .then((list) => {
                if (alive) setTopics(list ?? [])
            })
            .catch(() => {
                /* the header counts what it has; the conversation still opens */
            })
        return () => {
            alive = false
        }
    }, [agentId, channel, topicId === undefined]) // eslint-disable-line react-hooks/exhaustive-deps

    const open = useTurns((s) => s.open)
    const close = useTurns((s) => s.close)
    useEffect(() => {
        if (!topicId || held) return
        void open(agentId, topicId, channel)
        return () => close(agentId, topicId)
    }, [agentId, topicId, channel, held, open, close])

    const key = topicKey(agentId, topicId ?? '')
    const opening = useMemo(() => greeting(), [key])
    const state = useTurns((s) => s.topics[key]) ?? EMPTY
    // A new chat has no usage yet: start the ring at zero on the agent's own model, whose window is
    // known. A chosen model's window comes only with its first reply.
    const defaultWindow = health?.model?.context_window
    const usage = state.context ?? (!chatChoice?.model && defaultWindow ? { used: 0, window: defaultWindow } : null)

    const meta = useTurns((s) => s.meta[key])
    const said = state.entries.length > 0
    useEffect(() => {
        if (said && topicId) topicUsed(topicId)
    }, [said, topicId])
    const { jump, onJumped } = useJump()
    const prompts = useTurns((s) => s.prompts[key])
    const connection = useConnection((s) => s.state[key]) ?? 'connecting'
    const {
        send,
        sendNow,
        sendAudio,
        command,
        loadOlder,
        loadThrough,
        react,
        clientEvent,
        saveClientState,
        answerQuestions,
        answerSensitive,
        dispatch,
    } = useTurns.getState()

    // A first message typed on Home goes out once this chat's connection is up.
    useEffect(() => {
        if (connection !== 'open' || !topicId) return
        const h = handoff.take(agentId, topicId)
        if (h) send(agentId, topicId, h.text, h.attachments, h.spoken)
    }, [connection, agentId, topicId]) // eslint-disable-line react-hooks/exhaustive-deps

    // "Back online" shows for a moment after a drop.
    const wasDown = useRef(false)
    const [reconnected, setReconnected] = useState(false)
    useEffect(() => {
        if (connection === 'reconnecting' || connection === 'offline')
            wasDown.current = true
        else if (connection === 'open' && wasDown.current) {
            wasDown.current = false
            setReconnected(true)
            const t = setTimeout(() => setReconnected(false), 3000)
            return () => clearTimeout(t)
        }
    }, [connection])

    const scripts = useMemo(() => Object.values(state.scripts), [state.scripts])
    const workers = useMemo(() => Object.values(state.workers), [state.workers])
    const openWork = useMemo(
        () => ({
            open: (id: string) => {
                setOpenedWork(id)
            },
            title: (id: string) => {
                const worker = state.workers[id]
                return worker && (worker.consultee ? `${worker.consultee} · ${worker.task}` : worker.task)
            },
        }),
        [state.workers]
    )
    const sideAsk = useSideAsk(sideChat.open ? sideChat : null, agentId, channel, topicId ?? '')

    const modelName = modelNames.model
    // An app's chat lives beside its app, never in the island.
    const companion = useCompanionToggle(agentId, channelProp ? undefined : topicId)
    const remote = useRemoteToggle(agentId, channelProp ? undefined : topicId)
    // The computer lending its tools here, on every device but that one.
    const host = useRemote((s) => (topicId && !channelProp ? s.seen[topicKey(agentId, topicId)] : undefined))
    const elsewhere = useRemote((s) => !!host && host.host_id !== s.me?.host_id)
    const running = useRunningWork({
        agentId,
        topicId: topicId ?? '',
        scripts,
        workers,
        agentName,
        channel,
        opened: openedWork,
        onOpenedClose: closeOpenedWork,
        aside: sideChat.open
            ? {
                  id: sideChat.id,
                  onClose: closeSideChat,
                  content: (
                      <SideChatPanel
                          agentId={agentId}
                          agentName={agentName}
                          agentImage={agentImage}
                          modelName={modelName}
                          question={sideChat.question}
                          turn={sideAsk.turn}
                          problem={sideAsk.problem}
                          onRetry={sideAsk.retry}
                      />
                  ),
              }
            : null,
    })

    const mayPromote = !!agent && canManageArtifacts(agent) && !!topicId
    const promotion = useMemo(
        () =>
            mayPromote
                ? {
                      files: state.files,
                      promote: (file: SessionFileRecord) =>
                          promoteTopicFile(agentId, channel, topicId!, { filename: file.filename }).then(
                              () => {
                                  toast.success(`Promoted "${file.filename}" to artifacts.`)
                                  return true
                              },
                              (e) => {
                                  toast.error("Couldn't promote the file", e instanceof Error ? e.message : undefined)
                                  return false
                              }
                          ),
                  }
                : null,
        [mayPromote, state.files, agentId, channel, topicId]
    )

    const referring = useMemo(
        () =>
            draft
                ? {
                      files: state.files,
                      refer: (reference: Reference) => {
                          useDrafts.getState().refer(draft, reference)
                          // After the preview it may have been pressed in has given the focus back.
                          requestAnimationFrame(() => focusMessageField(composerBox.current))
                      },
                  }
                : null,
        [draft, state.files]
    )

    // Nothing said here yet, and that is known: a conversation still loading is not a new one.
    const fresh = state.entries.length === 0 && state.phase === 'idle' && (!!meta?.loaded || (!!topicId && isNewTopic(topicId)))

    const lastRequestText = () => {
        for (let i = state.entries.length - 1; i >= 0; i--) {
            const r = state.entries[i].content.Request
            if (r && !('unattended' in r.content)) return requestText(r.content)
        }
        return ''
    }

    const clientContext = (call: ClientCallView) => ({
        callId: call.callId,
        agentId,
        topicId: topicId ?? '',
        sendEvent: (text: string, data?: unknown) =>
            clientEvent(agentId, topicId ?? '', text, data, call.callId),
        saveState: (s: unknown) =>
            saveClientState(agentId, topicId ?? '', call.callId, s),
    })

    const failed = health?.state === 'failed'
    const title = conversationTitle(
        state.title || topics.find((t) => t.topic_id === topicId)?.title,
        topicId
    )

    const address = useLocation()
    const navigate = useNavigate()
    const left = new URLSearchParams(address.search).get('channel')
    useRecordRecent(
        topicId && state.entries.length && title !== UNTITLED
            ? { href: left ? `${address.pathname}?channel=${left}` : address.pathname, title, kind: 'chat', agentId }
            : null
    )

    // Deleting the conversation on screen: the server refuses while a turn runs in it.
    const [deleting, setDeleting] = useState<DeleteTarget | null>(null)
    // The two sit at the end of the topic row at every width. They keep their border on a phone
    // too: a bare icon read as an unlabelled decoration the reviewer could not tell was a button.
    const deleteConversation = topicId ? (
        <IconButton
            variant="ghost"
            icon="trash"
            aria-label="Delete conversation"
            onClick={() => setDeleting({ topic: topicId, title })}
        />
    ) : null

    useAction('stop', !!topicId && state.phase !== 'idle' && { run: () => command(agentId, topicId, 'abort') })
    useAction('delete-chat', !!topicId && { title: 'Delete conversation…', run: () => setDeleting({ topic: topicId, title }) })
    // Only what the agent's own list shows can be pinned: not an app's chat, nor one nothing was said in.
    const pin = usePin(agentId, !header && !channelProp && state.entries.length > 0 ? topicId : undefined)
    useAction('pin', !header && !channelProp && !!topicId && state.entries.length > 0 && { title: pin.pinned ? 'Unpin conversation' : 'Pin conversation', run: () => void pin.toggle() })

    // The same fresh topic the picker's "New conversation" opens, one click from the header.
    const newConversation = (
        <IconButton variant="ghost" icon="plus" aria-label="New conversation" onClick={() => onNavigate(newTopicId())} />
    )

    return (
        <div data-chat-area className="relative isolate flex min-h-0 flex-1 flex-col">
            {!mobile && <PageCrown agentId={agentId} />}
            <PageBackdrop page={fresh ? 'new' : state.entries.length > 0 || meta?.loaded ? 'chat' : undefined} narrow={mobile || narrow} plain={!!header || !!channelProp}>
                <TopOverlay
                    ref={topBox}
                    scrolled={scrolled}
                    barRef={barBox}
                    solid={mobile}
                    still={stillTop}
                    below={
                        <>
                            {/* An app's own header says it, in the panel beside this. */}
                            {!header && <ConnectionBanner />}
                            {chrome?.below}
                            <AgentStateBanner
                                agentName={agentName}
                                agentId={agentId}
                                health={health}
                                setup={setup}
                                samples={samples}
                                connection={connection}
                                reconnected={reconnected}
                                onRetryNow={() =>
                                    void restartAgent(agentId).catch((e) =>
                                        toast.error("Couldn't restart the agent", e.message)
                                    )
                                }
                                configHref={`/${agentId}/config`}
                            />
                        </>
                    }
                >
                    {header ? (
                        header({
                            title,
                            topics,
                            busy: state.phase !== 'idle',
                            empty: state.entries.length === 0 && state.phase === 'idle',
                            remove: () => topicId && setDeleting({ topic: topicId, title }),
                        })
                    ) : (
                    <ConversationHeader
                        agentId={agentId}
                        title={title}
                        meta={chrome?.meta}
                        current={{ topic: topicId, channel: channelProp }}
                        agentName={agentName}
                        share={
                            topicId && !chrome?.unshareable
                                ? { topicId, agent, agentName, empty: state.entries.length === 0 && state.phase === 'idle' }
                                : undefined
                        }
                        status={{
                            // This topic's turn, not any of the agent's, decides running.
                            state:
                                !failed && state.phase !== 'idle'
                                    ? 'running'
                                    : agentState(health && { ...health, live: false }),
                            detail: state.phase !== 'idle' ? 'replying' : undefined,
                        }}
                        mobileTrailing={
                            <>
                                {deleteConversation}
                                {newConversation}
                            </>
                        }
                        liveTopics={topics
                            .filter((t) => t.is_thinking)
                            .map((t) => t.topic_id)}
                        trailing={
                            <>
                                {deleteConversation}
                                {newConversation}
                            </>
                        }
                    />
                    )}
                </TopOverlay>

                {/* The conversation runs the full width and the details card floats over its right
                    edge, so the messages' scroll bar sits at the panel's edge, not beside the card. */}
                <div className="relative flex min-h-0 flex-1">
                <div className="relative flex min-h-0 min-w-0 flex-1 flex-col">
                <ReferringContext.Provider value={referring}>
                <PromotionContext.Provider value={promotion}>
                    <OpenWork.Provider value={openWork}>
                        {chrome?.surface && (
                            <div
                                className="absolute inset-0 z-1 flex min-h-0 flex-col"
                                style={{ '--surface-top': `${stillTop ? 0 : topHeight}px`, '--surface-bottom': `${composerHeight}px` } as CSSProperties}
                            >
                                {chrome.surface}
                            </div>
                        )}
                        <div inert={!!chrome?.surface} className={`flex min-h-0 flex-1 flex-col ${chrome?.surface ? 'invisible' : ''}`}>
                        <MessageList
                            liveReplies={onCall && call.repliesSpoken}
                            liveSpeaking={call.speaking}
                            topicId={topicId}
                            topInset={stillTop ? 0 : topHeight}
                            bottomInset={composerHeight}
                            compact={narrow}
                            onScrollbarWidth={setScrollbarWidth}
                            onScrolled={setScrolled}
                            meltAt={mobile ? undefined : barHeight}
                            state={state}
                            loading={!meta?.loaded && !(topicId && isNewTopic(topicId))}
                            agent={{ id: agentId, name: agentName, image: agentImage, live: ['live', 'running'].includes(agentState(health)) }}
                            greeting={chrome?.greeting ?? opening}
                            greetingMeta={chrome?.greetingMeta}
                            greetingAction={chrome?.greetingAction}
                            hasOlder={!!meta?.loaded && !meta.exhausted}
                            loadingOlder={!!meta?.loadingOlder}
                            onLoadOlder={() => void loadOlder(agentId, topicId ?? '')}
                            prompts={prompts}
                            onLoadThrough={(mark) => loadThrough(agentId, topicId ?? '', mark)}
                            jump={meta?.loaded ? jump : undefined}
                            onJumped={onJumped}
                            onSendNow={(sentAt) => {
                                sendNow(agentId, topicId ?? '', sentAt)
                                // The button goes: back to typing, but without raising a phone's keyboard.
                                if (!narrow) focusMessageField(composerBox.current)
                            }}
                            onReact={(uid, emoji, action) =>
                                react(agentId, topicId ?? '', uid, emoji, action)
                            }
                            clientCalls={(turn: Turn, running) =>
                                renderClientCalls(turn, running, clientContext)
                            }
                            trailCalls={(turns: Turn[], turn: Turn, running) =>
                                renderTrailCalls(turns, turn, running, clientContext, chrome?.callNote)
                            }
                            questions={(turn: Turn) =>
                                renderQuestions(turn, state.refusals, (answer) =>
                                    answerQuestions(agentId, topicId ?? '', answer)
                                )
                            }
                            pages={(turn: Turn) =>
                                renderPages(turn, {
                                    agentId,
                                    topicId: topicId ?? '',
                                    channel,
                                    pageStates: state.pageStates,
                                })
                            }
                            error={
                                (state.error || state.unsent || chrome?.tail) && (
                                    <div className="flex flex-col gap-8">
                                        {chrome?.tail}
                                        {state.error && (
                                            <ErrorNotice
                                                kind={state.error.kind}
                                                message={state.error.message}
                                                agentName={agentName}
                                                agentId={agentId}
                                                onRetry={() => {
                                                    const text = lastRequestText()
                                                    if (text) send(agentId, topicId ?? '', text)
                                                }}
                                                configHref={`/${agentId}/config`}
                                                providersHref="/settings/providers"
                                                healthHref={`/${agentId}/config`}
                                            />
                                        )}
                                        {state.unsent && (
                                            <ErrorNotice
                                                kind="not_sent"
                                                message={unsentMessage(state.unsent)}
                                                agentName={agentName}
                                                agentId={agentId}
                                                configHref={`/${agentId}/config`}
                                                providersHref="/settings/providers"
                                                healthHref={`/${agentId}/config`}
                                            />
                                        )}
                                    </div>
                                )
                            }
                        />
                        </div>
                    </OpenWork.Provider>
                </PromotionContext.Provider>
                </ReferringContext.Provider>

                {/* The composer floats over the messages: a solid box, over a fade to the page colour so the line below it stays readable. */}
                <div
                    ref={composerBox}
                    className="pointer-events-none absolute inset-x-0 bottom-0 z-10"
                >
                    <div aria-hidden className={`absolute inset-0 bg-gradient-to-t from-panel to-transparent ${chrome?.note ? 'from-85%' : 'from-60%'}`} />
                    {/* Padded like the message list, scroll bar included, so the composer lines up with the messages' column. */}
                    <div
                        className={`pointer-events-auto relative pt-24 pb-16 max-lg:pt-16 max-lg:pb-12 ${narrow ? 'pl-12 pr-[calc(12px+var(--scrollbar))]' : 'pl-24 pr-[calc(24px+var(--scrollbar))] max-lg:pl-12 max-lg:pr-[calc(12px+var(--scrollbar))]'}`}
                        style={{ '--scrollbar': `${scrollbarWidth}px` } as CSSProperties}
                    >
                    {/* The composer stays max-w-4xl plus its own 28px; the messages are narrower (max-w-3xl), inside it. */}
                    <div className="mx-auto w-full max-w-[calc(var(--container-4xl)+28px)]">
                    {chrome?.note && <div className="mb-8">{chrome.note}</div>}
                    {host && elsewhere && (
                        <HostLine offline={!host.connected} className="px-10 pb-8">
                            {hostWords(host)}
                        </HostLine>
                    )}
                    <Composer
                        draft={draft}
                        onCall={onCall}
                        context={usage ? { used: usage.used, window: usage.window, detail: modelName } : undefined}
                        companion={companion}
                        remote={remote}
                        work={running.work}
                        opened={running.opened}
                        beforeSend={
                            canOverrideModel && userId && topicId ? (
                                <ModelOverridePicker
                                    context={usage ?? undefined}
                                    defaultModel={health?.model ?? null}
                                    value={chatChoice}
                                    onChange={changeChatChoice}
                                    onAvailabilityChange={setModelChoiceAvailable}
                                />
                            ) : undefined
                        }
                        onTalk={voice?.live && topicId && !call.state ? call.start : undefined}
                        call={
                            call.state && (
                                <LiveCallRow
                                    agentId={agentId}
                                    aria-label="Live voice"
                                    role="group"
                                    state={call.state}
                                    elapsedSeconds={call.elapsedSeconds}
                                    reason={call.reason}
                                    muted={call.muted}
                                    onMutedChange={call.setMuted}
                                    spokenReplies={call.spokenReplies}
                                    onSpokenRepliesChange={call.setSpokenReplies}
                                    onEnd={call.end}
                                    onRestart={call.start}
                                    onDismiss={call.dismiss}
                                    note={callNote}
                                />
                            )
                        }
                        agentId={agentId}
                        agentName={agentName}
                        agentVoice={voice}
                        busy={state.phase !== 'idle'}
                        placeholder={chrome?.placeholder}
                        skills={chrome?.skills}
                        mentions={chrome?.mentions}
                        stopped={
                            stoppedChat
                                ? {
                                      message:
                                          stoppedChat.reason === 'missing'
                                              ? // A model of a deleted collection has only its id left, which says nothing.
                                                stoppedChat.provider.startsWith('collection.') && stoppedChat.name === stoppedChat.model
                                                  ? 'The model this agent used was deleted.'
                                                  : `The model “${stoppedChat.name}” is missing.`
                                              : canEditConfig
                                                ? `The model “${stoppedChat.name}” is not allowed for this role.`
                                                : `The model “${stoppedChat.name}” is not allowed for this agent. Ask its owner to choose another.`,
                                      action:
                                          canEditConfig ? (
                                              <Button size="sm" onClick={() => void navigate(`/${agentId}/config`)}>
                                                  Choose another model
                                              </Button>
                                          ) : undefined,
                                  }
                                : undefined
                        }
                        disabledReason={
                            chrome?.disabledReason
                                ? chrome.disabledReason
                                : failed
                                ? `${agentName} can't answer until it restarts`
                                : connection === 'offline'
                                  ? "You're offline"
                                  : canOverrideModel && chatChoice?.model && !modelChoiceAvailable
                                    ? 'The selected model is unavailable. Choose another model.'
                                    : undefined
                        }
                        onSend={(text, attachments, spoken, queue, references) =>
                            send(
                                agentId,
                                topicId ?? '',
                                text,
                                attachments,
                                spoken,
                                choice,
                                queue,
                                references,
                                chrome?.skills?.map((s) => s.name)
                            )
                        }
                        onSendAudio={(attachment, references, words) =>
                            sendAudio(
                                agentId,
                                topicId ?? '',
                                attachment,
                                choice,
                                references,
                                words
                            )
                        }
                        onCommand={(c) => command(agentId, topicId ?? '', c)}
                        onStop={() => command(agentId, topicId ?? '', 'abort')}
                        onSideChat={(question) =>
                            setSideChat({ open: true, id: nanoid(), question })
                        }
                    />
                    </div>
                    </div>
                </div>
                </div>
                </div>
            </PageBackdrop>

            <DeleteConversation
                agentId={agentId}
                channel={channel}
                target={deleting}
                onClose={() => setDeleting(null)}
                onDeleted={(topic) => {
                    onDeleted?.(topic)
                    onNavigate(newTopicId())
                }}
            />
            <SensitiveAskDialog
                ask={Object.values(state.asks)[0] ?? null}
                agentName={agentName}
                onAnswer={(askId, value) => answerSensitive(agentId, topicId ?? '', askId, value)}
            />
        </div>
    )
}
