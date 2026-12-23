import {
    Island,
    IslandActivity,
    IslandHead,
    IslandStop,
    IslandTool,
    Menu,
    MenuItem,
    Button,
    SharedItem,
    SharedItems,
    IslandAsk,
    useDismiss,
    type IslandAgent,
} from '@vizier/design'
import { useCallback, useEffect, useMemo, useRef, useState, type MouseEvent } from 'react'
import { getAgent, type Agent } from '../../api/endpoints/agents'
import type { CompanionAbilities, CompanionStatus, DesktopCompanion } from '../../api/transport'
import type { Turn, VizierAttachment } from '../../api/frames'
import { registerTopicClientTools } from '../../lib/clientTools'
import { computerCan, islandTools, type RequestState } from '../../lib/clientTools/computer'
import { callWords, closeMeans, comesBack, openRequest, sharedAnswer } from '../../lib/companion'
import { conversationTitle, UNTITLED } from '../../lib/conversations'
import { rewriteEntityLinks } from '../../lib/entityLinks'
import { emptyTopic } from '../../lib/frames'
import { replyAttachments, replySpoken, replyText } from '../../lib/messages'
import { useThinkingWord } from '../../lib/thinkingWords'
import { setTopicNotes } from '../../lib/topicNotes'
import { groupHistory, latestIntent, openTurn, turnEvents } from '../../lib/trail'
import { useAgents } from '../../stores/agents'
import { topicKey, useConnection } from '../../stores/connection'
import { useToasts } from '../../stores/toasts'
import { useTurns } from '../../stores/turns'
import { Composer } from '../chat/Composer'
import { LiveCallRow } from '../chat/LiveCallRow'
import { renderQuestions } from '../chat/Questions'
import { ReplyMedia } from '../chat/ReplyMedia'
import { useLiveVoice } from '../chat/useLiveVoice'
import { Markdown } from '../shared/Markdown'
import { Asks } from './Asks'
import { Choose } from './Choose'
import { useMeasured } from './Island'

const EMPTY = emptyTopic()

/** A message typed while the conversation still connects waits this long for it. */
const CONNECT_MS = 15_000

/** Resolves once the conversation's connection is up, or to false when it isn't in time. */
function connected(key: string): Promise<boolean> {
    if (useConnection.getState().state[key] === 'open') return Promise.resolve(true)
    return new Promise((resolve) => {
        const done = (ok: boolean) => {
            clearTimeout(timer)
            off()
            resolve(ok)
        }
        const timer = setTimeout(() => done(false), CONNECT_MS)
        const off = useConnection.subscribe((s) => s.state[key] === 'open' && done(true))
    })
}

type Props = {
    companion: DesktopCompanion
    status: Extract<CompanionStatus, { open: true }>
    agent: IslandAgent
    topicId: string
    /** The agents that can be chosen: those with the Computer connection. */
    agents: Agent[]
    serverName?: string
    onAgent: (agentId: string) => void
}

/** The island on one conversation. */
export function Talk({ companion, status, agent, topicId, agents, serverName, onAgent }: Props) {
    const { agentId, name } = agent
    const key = topicKey(agentId, topicId)
    const box = useMeasured(companion)
    const root = useRef<HTMLDivElement | null>(null)
    const picker = useRef<HTMLDivElement>(null)

    const state = useTurns((s) => s.topics[key]) ?? EMPTY
    const loaded = useTurns((s) => !!s.meta[key]?.loaded)
    const connection = useConnection((s) => s.state[key]) ?? 'connecting'
    const health = useAgents((s) => s.health[agentId])
    const notice = useToasts((s) => s.items[s.items.length - 1])
    const dismissNotice = useToasts((s) => s.dismiss)
    const { open, close, send, sendAudio, command, clientEvent, saveClientState, answerQuestions } = useTurns.getState()

    const [choosing, setChoosing] = useState(false)
    const [picking, setPicking] = useState(false)
    /** The person unfolded the island while the agent works. */
    const [unfolded, setUnfolded] = useState(false)
    const [abilities, setAbilities] = useState<CompanionAbilities | null>(null)
    /** The connection was lost while the agent worked, so its work was stopped. */
    const [cutOff, setCutOff] = useState(false)

    useEffect(() => {
        void open(agentId, topicId)
        return () => close(agentId, topicId)
    }, [agentId, topicId, open, close])

    useEffect(() => void companion.abilities().then(setAbilities, () => {}), [companion])

    // The agent's tools for this conversation, as far as its connection and this system allow.
    const { act, borrow } = computerCan(status, abilities?.borrow.state === 'yes')
    useEffect(() => registerTopicClientTools(key, islandTools({ act, borrow })), [key, act, borrow])

    // ── What is said ───────────────────────────────────────────────────────

    const turns = useMemo(() => groupHistory(state.entries), [state.entries])
    const busy = state.phase !== 'idle'
    const running = busy ? openTurn(turns) : undefined
    // An old conversation opens quietly; only what is said from here on is shown.
    const [before, setBefore] = useState<string | null>()
    useEffect(() => {
        if (loaded) setBefore((b) => (b === undefined ? (busy ? null : (turns[turns.length - 1]?.key ?? null)) : b))
    }, [loaded]) // eslint-disable-line react-hooks/exhaustive-deps
    const last = turns[turns.length - 1]
    const shownTurn = before !== undefined && last && last.key !== before ? last : undefined

    /** What goes with every message: the shell reads the connection again and says what is shared. */
    const prepare = useCallback(
        async (wantsControl = false) => {
            const lost = () => {
                useToasts.getState().push({ tone: 'error', title: 'Not sent.', message: 'There is no connection.' })
                return false
            }
            let note: string | null
            try {
                note = await companion.message(wantsControl)
            } catch {
                return lost()
            }
            // The agent has no Computer connection any more, so the shell ended companion mode.
            if (note === null) return false
            setTopicNotes(key, [note])
            setCutOff(false)
            setUnfolded(false)
            return (await connected(key)) || lost()
        },
        [companion, key]
    )
    const say = async (text: string, attachments?: VizierAttachment[], spoken?: boolean, queue?: boolean, wantsControl?: boolean) => {
        if (await prepare(wantsControl)) send(agentId, topicId, text, attachments, spoken, null, queue)
    }

    const stop = useCallback(async () => {
        // First what happens on the person's computer, then the agent's turn.
        await companion.stop().catch(() => {})
        command(agentId, topicId, 'abort')
    }, [companion, command, agentId, topicId])

    // ── Voice ──────────────────────────────────────────────────────────────

    const [voice, setVoice] = useState<{ stt: boolean; tts: boolean; live: boolean }>()
    useEffect(() => {
        let alive = true
        getAgent(agentId).then(
            (d) => alive && setVoice({ stt: d.stt, tts: d.tts, live: d.live_voice ?? false }),
            () => {}
        )
        return () => {
            alive = false
        }
    }, [agentId])

    const question = status.question
    const asksSecret = Object.keys(state.asks).length > 0
    // A sentence interrupts the agent, so nothing said while it waits for a click is sent: the
    // question would go away unanswered.
    const call = useLiveVoice({ agentId, topicId, before: async () => !question && !asksSecret && prepare() })
    const onCall = !!call.state && call.state !== 'ended' && call.state !== 'failed'

    // ── A window the agent asked to see ────────────────────────────────────

    const request = useMemo(() => (busy ? undefined : openRequest(turns)), [turns, busy])
    const offered = useRef<string>(undefined)
    useEffect(() => {
        if (!request || offered.current === request.callId) return
        offered.current = request.callId
        setChoosing(true)
    }, [request])

    const shared = async (names: string[]) => {
        setChoosing(false)
        if (!request || names.length === 0) return
        saveClientState(agentId, topicId, request.callId, { answer: 'shared', windows: names } satisfies RequestState)
        if (await prepare()) clientEvent(agentId, topicId, sharedAnswer(names), { shared: names }, request.callId)
    }

    // ── Coming and going ───────────────────────────────────────────────────

    const closing = closeMeans(busy, question)
    const put = useCallback(() => void (closing === 'hide' ? companion.hide() : companion.end()), [closing, companion])

    const seen = useRef({ busy, question: question?.id })
    useEffect(() => {
        const now = { busy: busy && !asksSecret, question: question?.id }
        if (!status.visible && comesBack(seen.current, now)) void companion.comeBack()
        seen.current = now
    }, [busy, asksSecret, question?.id, status.visible, companion])

    // Without the server nobody tells the agent to stop, so nothing more is done here.
    const wasOpen = useRef(false)
    useEffect(() => {
        if (connection === 'open') wasOpen.current = true
        else if (wasOpen.current) {
            wasOpen.current = false
            if (busy || question) {
                setCutOff(true)
                void companion.stop().catch(() => {})
            }
        }
    }, [connection]) // eslint-disable-line react-hooks/exhaustive-deps

    const closePicker = useCallback(() => setPicking(false), [])
    useDismiss(picking, closePicker, picker, undefined, closePicker)
    useEffect(() => {
        const onKey = (e: KeyboardEvent) => {
            if (e.key !== 'Escape' || e.defaultPrevented) return
            // An open menu takes it first; it closes itself.
            if (root.current?.querySelector('[role="menu"], [role="listbox"]')) return
            if (choosing) setChoosing(false)
            else put()
        }
        // Before the menus' own listeners, which take their menu away.
        window.addEventListener('keydown', onKey, true)
        return () => window.removeEventListener('keydown', onKey, true)
    }, [choosing, put])

    const talking = !question && !choosing && !asksSecret
    const mini = busy && talking && !unfolded
    // Ready to type in whenever the island comes to the front.
    useEffect(() => {
        if (!talking || mini) return
        const focus = () => root.current?.querySelector('textarea')?.focus()
        if (document.hasFocus()) focus()
        window.addEventListener('focus', focus)
        return () => window.removeEventListener('focus', focus)
    }, [talking, mini])

    // ── What is drawn ──────────────────────────────────────────────────────

    const word = useThinkingWord(busy)
    const doing = [...(running?.clientCalls ?? [])].reverse().find((c) => c.category === 'computer' && !c.outcome)
    const activity = status.borrowed_now
        ? mini
            ? 'Using your mouse. Move it to take over'
            : 'Using your mouse and keyboard. Move the mouse or press a key to take over.'
        : ((running && latestIntent(turnEvents(running))) ?? (doing ? callWords(doing.tool, doing.args, status.shared) : `${word[0].toUpperCase()}${word.slice(1)}`))

    const title = conversationTitle(state.title, topicId)
    const closeTool = (
        <IslandTool icon="close" label={closing === 'hide' ? `Hide. ${name} keeps working` : 'End companion mode (Esc)'} onClick={put} />
    )
    const boxRef = useCallback(
        (el: HTMLDivElement | null) => {
            root.current = el
            box(el)
        },
        [box]
    )

    // A place in the app can't be opened here: the main window shows the conversation instead.
    const onLink = (e: MouseEvent) => {
        const link = (e.target as Element).closest('a')
        if (!link || link.origin !== location.origin) return
        e.preventDefault()
        void companion.openChat()
    }

    const usage = state.context ?? (health?.model?.context_window ? { used: 0, window: health.model.context_window } : null)
    const waitingFor = question ? (question.kind === 'step' ? 'needs you' : 'waiting for you') : asksSecret ? 'waiting for you' : undefined

    return (
        <Island ref={boxRef} windowed mini={mini}>
            {mini ? (
                <>
                    <IslandHead agent={agent} live title="" className="contents" />
                    <div className="flex min-w-0 flex-1" data-tauri-drag-region>
                        <IslandActivity borrowed={status.borrowed_now} className="pointer-events-none">
                            {onCall ? `On a call · ${activity}` : activity}
                        </IslandActivity>
                    </div>
                    <IslandStop onClick={() => void stop()} />
                    <IslandTool icon="chevron-down" label="Open the reply" onClick={() => setUnfolded(true)} />
                    {closeTool}
                </>
            ) : (
                <>
                    <IslandHead
                        data-tauri-drag-region
                        agent={agent}
                        live={busy}
                        title={choosing ? `What can ${name} see?` : undefined}
                        about={talking && title !== UNTITLED ? title : undefined}
                        waiting={waitingFor}
                        onPick={talking && !busy ? () => setPicking((p) => !p) : undefined}
                        picking={picking}
                    >
                        {busy && talking && (
                            <IslandTool icon="chevron-down" label="Collapse to one line" className="rotate-180" onClick={() => setUnfolded(false)} />
                        )}
                        {closeTool}
                    </IslandHead>
                    {picking && (
                        <div ref={picker}>
                            <Menu aria-label="Agents">
                                {agents.map((a) => (
                                    <MenuItem
                                        key={a.agent_id}
                                        role="menuitemradio"
                                        selected={a.agent_id === agentId}
                                        label={a.name}
                                        onClick={() => {
                                            setPicking(false)
                                            if (a.agent_id !== agentId) onAgent(a.agent_id)
                                        }}
                                    />
                                ))}
                                <p className="px-8 pt-4 pb-2 type-small text-faint">Another agent starts a new chat</p>
                            </Menu>
                        </div>
                    )}
                </>
            )}

            {question ? (
                <Asks question={question} agentName={name} onAnswer={(yes) => void companion.answer(question.id, yes)} onStop={() => void stop()} />
            ) : asksSecret ? (
                <IslandAsk title={`${name} needs a secret value`} yes={{ label: 'Open in chat', onClick: () => void companion.openChat() }}>
                    You give it in the chat, where the agent’s other secrets are.
                </IslandAsk>
            ) : choosing ? (
                <Choose
                    companion={companion}
                    abilities={abilities}
                    onAbilities={setAbilities}
                    onShared={(names) => void shared(names)}
                    onCancel={() => setChoosing(false)}
                />
            ) : (
                !mini && (
                    <>
                        {shownTurn && (
                            <div onClickCapture={onLink} className="flex max-h-360 flex-col gap-10 overflow-y-auto">
                                <Said turn={shownTurn} agentId={agentId} />
                                {renderQuestions(shownTurn, state.refusals, (answer) => void prepare().then((ok) => ok && answerQuestions(agentId, topicId, answer)))}
                            </div>
                        )}
                        {busy && <IslandActivity borrowed={status.borrowed_now}>{activity}</IslandActivity>}
                        {shownTurn && !busy && (
                            <div className="flex gap-8">
                                {status.marks > 0 && act && (
                                    <Button size="sm" onClick={() => void say('Do it for me.', undefined, undefined, undefined, true)}>
                                        Do it for me
                                    </Button>
                                )}
                                <Button size="sm" variant="ghost" onClick={() => void companion.openChat()}>
                                    Open in chat
                                </Button>
                            </div>
                        )}
                        {!busy && (
                            <SharedItems>
                                {status.shared.length > 0 &&
                                    status.shared.map((item) => (
                                        <SharedItem
                                            key={item.id}
                                            name={item.kind === 'screen' ? 'Entire screen' : item.title || item.app}
                                            screen={item.kind === 'screen'}
                                            onStop={() => void companion.unshare(item.id)}
                                        />
                                    ))}
                            </SharedItems>
                        )}
                        {abilities?.place.state === 'no' && !busy && (
                            <p className="type-small text-faint">
                                This system doesn’t let apps draw marks{abilities.borrow.state === 'no' && ' or borrow the mouse'}, so {name} describes where to click.
                            </p>
                        )}
                        {(cutOff || state.error || state.unsent) && (
                            <p role="alert" className="type-small text-failed-text">
                                {cutOff
                                    ? `The connection to ${serverName ?? 'Vizier'} was lost. Nothing more is done on your computer.`
                                    : (state.error?.message ?? 'The message was not sent.')}
                            </p>
                        )}
                    </>
                )
            )}
            {/* Kept while it is out of sight, so a message half typed is still there. */}
            <div hidden={mini || !talking}>
                <Composer
                    bare
                    hideHint
                    agentId={agentId}
                    agentName={name}
                    sttEnabled={voice?.stt ?? false}
                    ttsEnabled={voice?.tts ?? false}
                    busy={busy}
                    onTalk={voice?.live && !call.state ? () => void prepare().then((ok) => ok && call.start()) : undefined}
                    call={
                        call.state && (
                            <LiveCallRow
                                aria-label="Live voice"
                                role="group"
                                state={call.state}
                                elapsedSeconds={call.elapsedSeconds}
                                reason={call.reason}
                                onEnd={call.end}
                                onRestart={() => void prepare().then((ok) => ok && call.start())}
                                onDismiss={call.dismiss}
                            />
                        )
                    }
                    context={usage ? { used: usage.used, window: usage.window, detail: health?.model?.model } : undefined}
                    disabledReason={health?.state === 'failed' ? `${name} can't answer until it restarts` : connection === 'offline' ? "You're offline" : undefined}
                    beforeTools={
                        <IslandTool icon="app-window" label={status.shared.length ? 'Change what is shared' : 'Share a window'} onClick={() => setChoosing(true)} />
                    }
                    beforeSend={serverName && <span className="mr-8 max-w-120 truncate type-mono-xs text-faint">{serverName}</span>}
                    onSend={(text, attachments, spoken, queue) => void say(text, attachments, spoken, queue)}
                    onSendAudio={(attachment) => void prepare().then((ok) => ok && sendAudio(agentId, topicId, attachment, null))}
                    onCommand={(c) => (c === 'abort' ? void stop() : command(agentId, topicId, c))}
                    onStop={() => void stop()}
                />
            </div>
            {notice && !mini && (
                <button type="button" onClick={() => dismissNotice(notice.id)} className="text-left type-small text-faint">
                    <span className={notice.tone === 'error' ? 'text-failed-text' : undefined}>{notice.title}</span>
                    {notice.message && ` ${notice.message}`}
                </button>
            )}
        </Island>
    )
}

/** The newest thing the agent said in a turn. */
function Said({ turn, agentId }: { turn: Turn; agentId: string }) {
    const response = turn.outcome?.content.Response
    const onTheWay = [...turn.blocks].reverse().find((b) => b.kind === 'message')
    const text = (response && replyText(response.content)) ?? (onTheWay?.kind === 'message' ? onTheWay.text : null)
    const attachments = replyAttachments(response?.content, response?.attachments)
    const spoken = replySpoken(response?.content)
    return (
        <>
            {!!text && !spoken && <Markdown>{rewriteEntityLinks(agentId, text)}</Markdown>}
            {attachments.length > 0 && <ReplyMedia attachments={attachments} spoken={spoken} openTranscript={!!spoken} delivered />}
        </>
    )
}
