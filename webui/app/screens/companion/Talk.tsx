import {
    Island,
    IslandBorrowed,
    IslandHead,
    IslandModel,
    IslandRule,
    IslandSaid,
    IslandTool,
    Menu,
    MenuItem,
    Button,
    SharedTool,
    IslandAsk,
    type IslandAgent,
    focusMessageField,
} from '@vizier/design'
import { useCallback, useEffect, useId, useMemo, useRef, useState, type MouseEvent } from 'react'
import { getAgent, type Agent } from '../../api/endpoints/agents'
import type { CompanionAbilities, CompanionStatus, DesktopCompanion } from '../../api/transport'
import type { Turn, VizierAttachment } from '../../api/frames'
import { registerTopicClientTools } from '../../lib/clientTools'
import { computerCan, islandTools, type RequestState } from '../../lib/clientTools/computer'
import { callWords, closeMeans, comesBack, openRequest, sharedAnswer, shortModel, turnWords } from '../../lib/companion'
import { conversationTitle, UNTITLED } from '../../lib/conversations'
import { rewriteEntityLinks } from '../../lib/entityLinks'
import { canSendNow, emptyTopic } from '../../lib/frames'
import { replyAttachments, replyError, replySpoken } from '../../lib/messages'
import { readChatChoice, writeChatChoice, type ChatChoice } from '../../lib/modelOverride'
import { useModelNames } from '../../lib/modelNames'
import { useAgentAllows } from '../../lib/access'
import { CHANNEL, topicDetail } from '../../api/endpoints/chat'
import { setTopicNotes } from '../../lib/topicNotes'
import { groupHistory, openTurn, outcomeDurationMs, turnEvents } from '../../lib/trail'
import { useAgents } from '../../stores/agents'
import { topicKey, useConnection } from '../../stores/connection'
import { useSession } from '../../stores/session'
import { useToasts } from '../../stores/toasts'
import { useTurns } from '../../stores/turns'
import { Composer } from '../chat/Composer'
import { LiveCallRow } from '../chat/LiveCallRow'
import { levelInForce, useModelChoices } from '../chat/modelChoices'
import { renderQuestions } from '../chat/Questions'
import { Trail } from '../chat/Trail'
import { ReplyMedia } from '../chat/ReplyMedia'
import { useCallNote } from '../chat/SpeechParts'
import { useAgentVoice } from '../chat/useAgentVoice'
import { useLiveVoice } from '../chat/useLiveVoice'
import { Markdown } from '../shared/Markdown'
import { Asks } from './Asks'
import { Choose } from './Choose'
import { useMeasured } from './Island'
import { Conversations, Models } from './Lists'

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
    /** The agents that can be chosen: every one the person may chat with. */
    agents: Agent[]
    serverName?: string
    onAgent: (agentId: string) => void
    /** Another conversation with the same agent; without one, a new chat. */
    onTopic: (topicId?: string) => void
}

/** What stands in the message box's place because the person opened it. */
type Opened = 'windows' | 'agents' | 'conversations' | 'models'

/** The island on one conversation. */
export function Talk({ companion, status, agent, topicId, agents, serverName, onAgent, onTopic }: Props) {
    const { agentId, name } = agent
    const key = topicKey(agentId, topicId)
    const box = useMeasured(companion)
    const root = useRef<HTMLDivElement | null>(null)

    const state = useTurns((s) => s.topics[key]) ?? EMPTY
    const loaded = useTurns((s) => !!s.meta[key]?.loaded)
    const connection = useConnection((s) => s.state[key]) ?? 'connecting'
    const health = useAgents((s) => s.health[agentId])
    const modelNames = useModelNames(health?.model?.provider, health?.model?.model)
    const notice = useToasts((s) => s.items[s.items.length - 1])
    const dismissNotice = useToasts((s) => s.dismiss)
    const { open, close, send, sendNow, sendAudio, command, clientEvent, saveClientState, answerQuestions } = useTurns.getState()

    const [opened, setOpened] = useState<Opened | null>(null)
    const [abilities, setAbilities] = useState<CompanionAbilities | null>(null)
    /** The connection was lost while the agent worked, so its work was stopped. */
    const [cutOff, setCutOff] = useState(false)

    useEffect(() => {
        void open(agentId, topicId)
        return () => close(agentId, topicId)
    }, [agentId, topicId, open, close])

    useEffect(() => void companion.abilities().then(setAbilities, () => {}), [companion])

    // The agent's tools for this conversation, as far as the person and this system allow.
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

    /** What goes with every message: the shell says what is shared, and whether Companion is still on. */
    const prepare = useCallback(
        async (wantsControl = false) => {
            const lost = () => {
                useToasts.getState().push({ tone: 'error', title: 'Not sent.', message: 'There is no connection.' })
                return false
            }
            let notes: string[] | null
            try {
                notes = await companion.message(wantsControl)
            } catch {
                return lost()
            }
            // Companion was turned off meanwhile, so the shell ended it.
            if (notes === null) return false
            setTopicNotes(key, notes)
            setCutOff(false)
            return (await connected(key)) || lost()
        },
        [companion, key]
    )
    const sendQueuedNow = (sentAt: string | undefined) => {
        sendNow(agentId, topicId, sentAt)
        focusMessageField(root.current)
    }
    const say = async (text: string, attachments?: VizierAttachment[], spoken?: boolean, queue?: boolean, wantsControl?: boolean) => {
        if (await prepare(wantsControl)) send(agentId, topicId, text, attachments, spoken, override, queue)
    }

    // ── The model ──────────────────────────────────────────────────────────

    const userId = useSession((s) => s.user?.user_id)
    const mayChoose = useAgentAllows(agentId, 'override_model') && !!userId
    // The same choice as under the chat's message box, so it is there in both.
    const preference = useMemo(() => (userId ? { userId, agentId, channelId: CHANNEL, topicId } : null), [userId, agentId, topicId])
    const [choice, setChoice] = useState<ChatChoice | null>(() => preference && readChatChoice(preference))
    const models = useModelChoices(choice, health?.model)
    const override = mayChoose ? choice : null
    const model = override?.model?.model ?? health?.model?.model

    const stop = useCallback(async () => {
        // First what happens on the person's computer, then the agent's turn.
        await companion.stop().catch(() => {})
        command(agentId, topicId, 'abort')
    }, [companion, command, agentId, topicId])

    // ── Voice ──────────────────────────────────────────────────────────────

    const voice = useAgentVoice(agentId)

    const question = status.question
    const asksSecret = Object.keys(state.asks).length > 0
    // A sentence said while the agent waits for a click joins its work: the question stays.
    const draft = useId()
    const call = useLiveVoice({ agentId, topicId, voice, message: { draft, choice: override }, before: () => prepare() })
    const callNote = useCallNote(agentId, name, voice, call)
    const onCall = !!call.state && call.state !== 'ended' && call.state !== 'failed'

    // ── A window the agent asked to see ────────────────────────────────────

    const request = useMemo(() => (busy ? undefined : openRequest(turns)), [turns, busy])
    const offered = useRef<string>(undefined)
    useEffect(() => {
        if (!request || offered.current === request.callId) return
        offered.current = request.callId
        setOpened('windows')
    }, [request])

    const shared = async (names: string[]) => {
        setOpened(null)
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

    // Nothing can be asked before something is shared. While the agent works it goes on with what
    // is left, so its last window closing does not hide what it does; nor a call that can be ended.
    const mustChoose = status.shared.length === 0 && !busy && !onCall
    const free = !question && !asksSecret
    // The conversation, the agent and the model stay as they are while the agent works.
    const view = !free ? null : mustChoose ? 'windows' : busy && opened !== 'windows' ? null : opened
    const choosing = view === 'windows'
    // The models open under the message box, which stays.
    const choosingModel = view === 'models'
    const talking = free && (!view || choosingModel)
    const typing = talking && !choosingModel
    // What was open before a message was sent does not come back when its answer is done.
    useEffect(() => {
        if (busy) setOpened((o) => (o === 'windows' ? o : null))
    }, [busy])
    const toggle = (what: Opened) => () => setOpened((o) => (o === what ? null : what))

    useEffect(() => {
        const onKey = (e: KeyboardEvent) => {
            if (e.key !== 'Escape' || e.defaultPrevented) return
            // An open menu takes it first; it closes itself.
            if (talking && root.current?.querySelector('[role="menu"], [role="listbox"]')) return
            if (view && !mustChoose) setOpened(null)
            else put()
        }
        // Before the menus' own listeners, which take their menu away.
        window.addEventListener('keydown', onKey, true)
        return () => window.removeEventListener('keydown', onKey, true)
    }, [talking, view, mustChoose, put])

    // Ready to type in whenever the island comes to the front.
    useEffect(() => {
        if (!typing) return
        const focus = () => focusMessageField(root.current)
        if (document.hasFocus()) focus()
        window.addEventListener('focus', focus)
        return () => window.removeEventListener('focus', focus)
    }, [typing])

    // ── What is drawn ──────────────────────────────────────────────────────

    const doing = [...(running?.clientCalls ?? [])].reverse().find((c) => c.category === 'computer' && !c.outcome)
    const activity = doing && callWords(doing.tool, doing.args, status.shared)
    // What was just asked may not be a turn yet; the agent is at work all the same.
    const starting = busy && (!running || running !== shownTurn)

    // The conversation itself carries only a name given while it is open; an older one is read.
    const [saved, setSaved] = useState<string | null>()
    useEffect(() => {
        let alive = true
        topicDetail(agentId, topicId).then(
            (t) => alive && setSaved(t.title ?? null),
            // A new conversation is not stored until something is said in it.
            () => alive && setSaved(null)
        )
        return () => {
            alive = false
        }
    }, [agentId, topicId])
    const title = conversationTitle(state.title || saved, topicId)
    const about = title !== UNTITLED || state.entries.length ? title : loaded && saved !== undefined ? 'New chat' : undefined
    const first = status.shared[0]
    const closeTool =
        view && !mustChoose ? (
            // Its own key: the press that puts the models away must not land on the button that ends companion mode.
            <IslandTool key="back" icon="close" label="Back (Esc)" onClick={() => setOpened(null)} />
        ) : (
            <IslandTool key="close" icon="close" label={closing === 'hide' ? `Hide. ${name} keeps working` : 'End companion mode (Esc)'} onClick={put} />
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
        <Island ref={boxRef} windowed agentId={agentId}>
            <IslandHead
                data-tauri-drag-region
                agent={agent}
                live={busy}
                title={choosing ? `What can ${name} see?` : undefined}
                about={free && !choosing ? about : undefined}
                onAbout={busy ? undefined : toggle('conversations')}
                aboutOpen={view === 'conversations'}
                waiting={waitingFor}
                onPick={free && !choosing && !busy ? toggle('agents') : undefined}
                picking={view === 'agents'}
            >
                {free && !choosing && !busy && <IslandTool icon="plus" label="New chat" onClick={() => onTopic()} />}
                {!choosing && <IslandTool icon="external" label="Open in chat" onClick={() => void companion.openChat()} />}
                {closeTool}
            </IslandHead>

            {question ? (
                <Asks question={question} agentName={name} onAnswer={(yes) => void companion.answer(question.id, yes)} onStop={() => void stop()} />
            ) : asksSecret ? (
                <IslandAsk title={`${name} needs a secret value`} yes={{ label: 'Open in chat', onClick: () => void companion.openChat() }}>
                    You give it in the chat, where the agent’s other secrets are.
                </IslandAsk>
            ) : view === 'agents' ? (
                <Menu aria-label="Agents">
                    {agents.map((a) => (
                        <MenuItem
                            key={a.agent_id}
                            role="menuitemradio"
                            selected={a.agent_id === agentId}
                            label={a.name}
                            onClick={() => (a.agent_id === agentId ? setOpened(null) : onAgent(a.agent_id))}
                        />
                    ))}
                    <p className="px-8 pt-4 pb-2 type-small text-faint">Another agent starts a new chat, and you choose again what it can see</p>
                </Menu>
            ) : view === 'conversations' ? (
                <Conversations agentId={agentId} agentName={name} topicId={topicId} onSelect={(id) => (id === topicId ? setOpened(null) : onTopic(id))} />
            ) : (
                <>
                    {/* The last window may have closed with the work: the answer is still there to read. */}
                    {shownTurn && (talking || mustChoose) && (
                        <div onClickCapture={onLink} className={`flex flex-col gap-10 overflow-y-auto ${choosing || choosingModel ? 'max-h-200' : 'max-h-360'}`}>
                            <Said turn={shownTurn} agentId={agentId} agentName={name} live={shownTurn === running} doing={activity} />
                            {renderQuestions(shownTurn, state.refusals, (answer) => void prepare().then((ok) => ok && answerQuestions(agentId, topicId, answer)))}
                        </div>
                    )}
                    {starting && talking && <Trail trail={[]} live agentName={name} agentId={agentId} />}
                    {talking &&
                        state.queued.map((q) => (
                            <IslandSaid key={q.id} waiting={{ sending: q.sending, failed: q.nowFailed, onSendNow: canSendNow(q) ? () => sendQueuedNow(q.sentAt) : undefined }}>
                                {q.text.trim() || (q.recording ? 'Voice message' : 'Attached files')}
                            </IslandSaid>
                        ))}
                    {busy && talking && status.borrowed_now && <IslandBorrowed />}
                    {shownTurn && talking && !busy && status.marks > 0 && act && (
                        <div>
                            <Button size="sm" onClick={() => void say('Do it for me.', undefined, undefined, undefined, true)}>
                                Do it for me
                            </Button>
                        </div>
                    )}
                    {abilities?.place.state === 'no' && talking && !busy && (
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
                    {(shownTurn || busy) && (talking || mustChoose) && <IslandRule />}
                    {choosing && (
                        <Choose
                            companion={companion}
                            abilities={abilities}
                            onAbilities={setAbilities}
                            onShared={(names) => void shared(names)}
                            onCancel={mustChoose ? undefined : () => setOpened(null)}
                            serverName={serverName}
                        />
                    )}
                </>
            )}
            {/* Kept while it is out of sight, so a message half typed is still there. */}
            <div hidden={!talking}>
                <Composer
                    bare
                    boxId={draft}
                    onCall={onCall}
                    agentId={agentId}
                    agentName={name}
                    agentVoice={voice}
                    busy={busy}
                    onTalk={voice?.live && !call.state ? () => void prepare().then((ok) => ok && call.start()) : undefined}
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
                                onRestart={() => void prepare().then((ok) => ok && call.start())}
                                onDismiss={call.dismiss}
                                note={callNote}
                            />
                        )
                    }
                    context={usage ? { used: usage.used, window: usage.window, detail: models.current?.name ?? modelNames.model } : undefined}
                    disabledReason={health?.state === 'failed' ? `${name} can't answer until it restarts` : connection === 'offline' ? "You're offline" : override?.model && !models.available ? 'This model is unavailable. Choose another one.' : undefined}
                    beforeTools={
                        <SharedTool
                            name={!first ? 'Share a window' : first.kind === 'screen' ? 'Entire screen' : first.title || first.app}
                            more={Math.max(0, status.shared.length - 1)}
                            screen={first?.kind === 'screen'}
                            onClick={() => setOpened('windows')}
                        />
                    }
                    beforeSend={
                        mayChoose && model && (
                            <IslandModel
                                name={models.current?.name.replace(/^[^:]+:\s+/, '') ?? modelNames.model ?? shortModel(model)}
                                level={levelInForce(models)}
                                context={usage ?? undefined}
                                unavailable={!models.available}
                                disabled={busy}
                                open={choosingModel}
                                onClick={toggle('models')}
                            />
                        )
                    }
                    opened={
                        choosingModel
                            ? {
                                  content: (
                                      <Models
                                          models={models}
                                          onChange={(next) => {
                                              setChoice(next)
                                              if (preference) writeChatChoice(preference, next)
                                          }}
                                      />
                                  ),
                                  onClose: () => {
                                      models.reset()
                                      setOpened(null)
                                  },
                              }
                            : null
                    }
                    onSend={(text, attachments, spoken, queue) => void say(text, attachments, spoken, queue)}
                    onSendAudio={(attachment, _references, words) => void prepare().then((ok) => ok && sendAudio(agentId, topicId, attachment, override, undefined, words))}
                    onCommand={(c) => (c === 'abort' ? void stop() : command(agentId, topicId, c))}
                    onStop={() => void stop()}
                />
            </div>
            {notice && (
                <button type="button" onClick={() => dismissNotice(notice.id)} className="text-left type-small text-faint">
                    <span className={notice.tone === 'error' ? 'text-failed-text' : undefined}>{notice.title}</span>
                    {notice.message && ` ${notice.message}`}
                </button>
            )}
        </Island>
    )
}

/** What the person said in a turn, the work on it as one trail, and the newest thing the agent said to it. */
function Said({ turn, agentId, agentName, live, doing }: { turn: Turn; agentId: string; agentName: string; live: boolean; doing?: string }) {
    const response = turn.outcome?.content.Response
    const { asked, answer } = turnWords(turn)
    const attachments = replyAttachments(response?.content, response?.attachments)
    const spoken = replySpoken(response?.content)
    return (
        <>
            {asked.map((a) => (
                <IslandSaid key={a.id}>{a.text}</IslandSaid>
            ))}
            <Trail
                // Not the turn's own key, which changes when it ends: steps opened while it ran stay open.
                key={turn.request?.uid}
                trail={turnEvents(turn)}
                live={live}
                doing={doing}
                durationMs={outcomeDurationMs(turn.outcome)}
                failed={!!response && !!replyError(response.content)}
                aborted={turn.aborted}
                agentName={agentName}
                agentId={agentId}
            />
            {!!answer && !spoken && <Markdown>{rewriteEntityLinks(agentId, answer)}</Markdown>}
            {attachments.length > 0 && <ReplyMedia attachments={attachments} spoken={spoken} openTranscript={!!spoken} />}
        </>
    )
}
