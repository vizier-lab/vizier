import { askForHostSkill } from '../lib/hostSkills'
import { create } from 'zustand'
import {
    CHANNEL,
    topicDetail,
    topicFiles,
    topicHistory,
    topicPrompts,
    topicDetachedScripts,
    topicSubagents,
} from '../api/endpoints/chat'
import { appChannel } from '../api/endpoints/apps'
import { forwardLiveVoiceFrame, onLiveVoice } from '../lib/liveVoice/control'
import { recordReply } from '../lib/speech/device'
import { classifyFrame, type ChatMessage, type QuestionAnswerPayload, type VizierAttachment, type VizierRequestContent } from '../api/frames'
import { emptyTopic, reduce, type Action, type QueuedMessage, type TopicState } from '../lib/frames'
import { messageExtras } from '../lib/messageExtras'
import type { ChatChoice } from '../lib/modelOverride'
import type { Reference } from '../lib/references'
import { releaseForMessage } from '../lib/browser/handoff'
import { findClientTool, handleClientCall } from '../lib/clientTools'
import { beginCall, cancelCall, endCall } from '../lib/clientTools/running'
import { isInIsland } from '../lib/companion'
import { playNotify } from '../lib/sound'
import { isIsland, useCompanion } from './companion'
import { topicKey, useConnection } from './connection'
import { forgetRemote, holdsSocket, isHosting, onRemoteEnded, remoteError, remoteFrame, remoteReconnected } from './remote'
import { toast } from './toasts'
import { useUiVerify } from './uiVerify'
import { useSession } from './session'
import { useAgents } from './agents'
import type { PromptMark, HistoryPoint } from '../lib/prompts'

const PAGE = 50
/** How many left conversations are kept to draw again. */
const RECENT = 10

interface Meta {
    /** No older entries to load above the oldest held. */
    exhausted: boolean
    loadingOlder: boolean
    loaded: boolean
}

type TurnStore = {
    topics: Record<string, TopicState>
    meta: Record<string, Meta>
    /** Every prompt the person sent in each topic, as the server lists them (the prompt ruler). */
    prompts: Record<string, PromptMark[]>
    /** Loads the history back to one prompt, so the page can scroll to it. */
    loadThrough: (agentId: string, topicId: string, mark: HistoryPoint) => Promise<void>
    /** Opens a topic: history, files and detached scripts, then the socket. Safe to call again. */
    open: (agentId: string, topicId: string, channel?: string) => Promise<void>
    /** Leaves a topic. One the agent is still working on stays connected until it is done. */
    close: (agentId: string, topicId: string) => void
    /** Keeps nothing of a deleted conversation to draw again. */
    forget: (agentId: string, topicId: string, channel?: string) => void
    /** False when the connection is not up, and nothing was sent. */
    send: (
        agentId: string,
        topicId: string,
        text: string,
        attachments?: object[],
        spoken?: boolean,
        choice?: ChatChoice | null,
        /** Run as a new turn after the one in progress instead of steering it. */
        queue?: boolean,
        /** What the message is about. */
        references?: Reference[],
        /** The skills the page brings along, which the engine does not know. */
        hostSkills?: readonly string[]
    ) => boolean
    /** Has the agent read a waiting message at once, cutting off the step it is on. */
    sendNow: (agentId: string, topicId: string, sentAt: string | undefined) => void
    /** `words`: what this computer heard in the recording. Without them the server listens to it. */
    sendAudio: (agentId: string, topicId: string, attachment: object, choice?: ChatChoice | null, references?: Reference[], words?: string) => boolean
    /** A person's turn from a client tool's drawing (`sourceCallId`) or from an agent page (`page`, spec 063). */
    clientEvent: (agentId: string, topicId: string, text: string, data?: unknown, sourceCallId?: string, page?: { page_id: string; version: number }, attachments?: object[]) => void
    /** Save an agent page's state: one value per page, shared by its versions. */
    savePageState: (agentId: string, topicId: string, pageId: string, state: unknown) => void
    saveClientState: (agentId: string, topicId: string, callId: string, state: unknown) => void
    /** Submit (or dismiss) a question set the agent asked: one ordinary request, claimed once on the server. */
    answerQuestions: (agentId: string, topicId: string, answer: QuestionAnswerPayload) => void
    /** Hand a sensitive value to the script that asked, or decline. The value is sent once and kept nowhere. */
    answerSensitive: (agentId: string, topicId: string, askId: string, value: string | null) => void
    command: (agentId: string, topicId: string, command: 'abort' | 'checkpoint' | 'lobotomy') => void
    react: (agentId: string, topicId: string, uid: string, emoji: string, action: 'added' | 'removed') => void
    loadOlder: (agentId: string, topicId: string) => Promise<void>
    dispatch: (agentId: string, topicId: string, action: Action) => void
    /**
     * Draw a turn this tab did not start — a live voice utterance — in the thread, so the
     * conversation shows it while it is said rather than after a refresh. The stored request
     * replaces it later; calling twice with the same id adds nothing.
     */
    adoptTurn: (agentId: string, topicId: string, id: string, text: string, audio?: VizierAttachment) => void
    /** Take back a drawn live voice utterance that was never sent. */
    dropAdopted: (agentId: string, topicId: string, id: string) => void
    /** Re-reads the newest page, so a drawn stand-in gives way to what the server stored. */
    refreshHistory: (agentId: string, topicId: string) => Promise<void>
}

let nextId = 1

/** Conversations whose next reply this window asked to hear. */
const speakNext = new Set<string>()

/** The channel each open topic lives on: the WebUI's own, or an app's `app__<id>`. */
const channels = new Map<string, string>()

export const channelOf = (agentId: string, topicId: string) =>
    channels.get(topicKey(agentId, topicId)) ?? CHANNEL

/** The newest `open` of each topic: one left, or opened again, while it loads gives up. */
const opening = new Map<string, symbol>()

/**
 * What was still waiting for the agent when a conversation was left, and the entries it held
 * then. No read returns a waiting message before the agent stores it, so it is kept here for the
 * way back.
 */
const left = new Map<string, { queued: QueuedMessage[]; held: Set<string> }>()

const leftKey = (key: string, channel: string) => `${channel}/${key}`

type Snapshot = Pick<TopicState, 'entries' | 'files' | 'title' | 'context' | 'pageStates'> & { userId?: string }

/**
 * Conversations left idle, least recently left first. Reopening one draws it at once while it is
 * read again: nothing is heard of a closed conversation, so what is kept is never taken as current.
 * Memory only, so no chat content is left on disk.
 */
const recent = new Map<string, Snapshot>()

function keep(key: string, { entries, files, title, context, pageStates }: TopicState) {
    const user = useSession.getState().user
    // Signed out: the screen closes after the person is gone.
    if (!user) return
    recent.delete(key)
    recent.set(key, { userId: user.user_id, entries: entries.slice(-PAGE), files, title, context, pageStates })
    if (recent.size > RECENT) recent.delete(recent.keys().next().value!)
}

function recall(key: string): Omit<Snapshot, 'userId'> | undefined {
    const kept = recent.get(key)
    if (!kept || kept.userId !== useSession.getState().user?.user_id) return
    const { userId: _, ...snapshot } = kept
    return snapshot
}

/**
 * Conversations left while the agent was still busy, each with what to undo once it closes. The
 * turn's client tools are tied to the socket that sent it, so that socket stays until it is done.
 * One that lends this computer's tools (remote mode) stays until that is turned off.
 */
const away = new Map<string, (() => void)[]>()

export const busy = (topic?: TopicState) => !!topic && (topic.phase !== 'idle' || topic.queued.length > 0)

/** Run `undo` when a conversation left busy closes, or now if it is not being held. */
export function whenClosed(agentId: string, topicId: string, undo: () => void) {
    const held = away.get(topicKey(agentId, topicId))
    if (held) held.push(undo)
    else undo()
}

function request(
    content: VizierRequestContent,
    attachments?: object[],
    spoken?: boolean,
    choice?: ChatChoice | null,
    references?: Reference[]
) {
    return {
        timestamp: new Date().toISOString(),
        user: useSession.getState().user?.username ?? '',
        content,
        ...messageExtras({ choice, attachments, references }),
        ...(spoken ? { expect_audio_reply: true } : {}),
    }
}

export const useTurns = create<TurnStore>()((set, get) => {
    const update = (key: string, fn: (s: TopicState) => TopicState) =>
        set((cur) => ({ topics: { ...cur.topics, [key]: fn(cur.topics[key] ?? emptyTopic()) } }))
    const setMeta = (key: string, patch: Partial<Meta>) =>
        set((cur) => ({
            meta: { ...cur.meta, [key]: { ...{ exhausted: false, loadingOlder: false, loaded: false }, ...cur.meta[key], ...patch } },
        }))

    /** Re-reads the topic's prompts. Best effort: the ruler keeps the list it had. */
    const refreshPrompts = async (agentId: string, topicId: string) => {
        const key = topicKey(agentId, topicId)
        try {
            const marks = (await topicPrompts(agentId, topicId, channelOf(agentId, topicId))) ?? []
            set((cur) => ({ prompts: { ...cur.prompts, [key]: marks } }))
        } catch {
            /* the ruler keeps what it had */
        }
    }

    /** Re-reads the newest page, so stand-ins give way to what the server stored. */
    const refreshHistory = async (agentId: string, topicId: string) => {
        const key = topicKey(agentId, topicId)
        void refreshPrompts(agentId, topicId)
        try {
            const entries = await topicHistory(agentId, topicId, {
                limit: PAGE,
                channel: channelOf(agentId, topicId),
            })
            // It may have closed during the read.
            if (get().topics[key]) update(key, (s) => reduce(s, { type: 'history', entries: entries ?? [] }))
        } catch {
            /* the stand-ins stay until the next read */
        }
    }

    /** After every change: a turn that just ended is read back, and the next queued message goes. */
    const settle = (agentId: string, topicId: string, before: TopicState['phase']) => {
        const key = topicKey(agentId, topicId)
        const state = get().topics[key]
        if (!state) return
        // The agent's live dot follows its health, which is polled: read it at once when a turn
        // starts or ends, and again once the server has settled its mark.
        if ((before === 'idle') !== (state.phase === 'idle')) {
            const { refreshHealth } = useAgents.getState()
            void refreshHealth()
            setTimeout(() => void refreshHealth(), 1000)
        }
        if (before !== 'idle' && state.phase === 'idle') void refreshHistory(agentId, topicId)
    }

    const dispatch: TurnStore['dispatch'] = (agentId, topicId, action) => {
        const key = topicKey(agentId, topicId)
        const before = get().topics[key]?.phase ?? 'idle'
        update(key, (s) => reduce(s, action))
        settle(agentId, topicId, before)
    }

    /** Closes the socket and forgets the conversation. */
    const drop = (agentId: string, topicId: string) => {
        useConnection.getState().close(agentId, topicId)
        forgetRemote(agentId, topicId)
        const key = topicKey(agentId, topicId)
        const topic = get().topics[key]
        if (topic && get().meta[key]?.loaded && !busy(topic)) keep(leftKey(key, channelOf(agentId, topicId)), topic)
        if (topic?.queued.length) {
            left.set(leftKey(key, channelOf(agentId, topicId)), {
                queued: topic.queued,
                held: new Set(topic.entries.map((e) => e.uid)),
            })
        }
        const undo = away.get(key)
        away.delete(key)
        channels.delete(key)
        opening.delete(key)
        set((cur) => {
            const { [key]: _t, ...topics } = cur.topics
            const { [key]: _m, ...meta } = cur.meta
            return { topics, meta }
        })
        undo?.forEach((f) => f())
    }

    const dropIfDone = (agentId: string, topicId: string) => {
        const key = topicKey(agentId, topicId)
        if (away.has(key) && !busy(get().topics[key]) && !holdsSocket(agentId, topicId)) drop(agentId, topicId)
    }
    onRemoteEnded(dropIfDone)

    // Nothing held for one person outlives their sign-in.
    useSession.subscribe((state, before) => {
        if (!before.user || state.user?.user_id === before.user.user_id) return
        for (const key of [...away.keys()]) {
            const cut = key.indexOf('/')
            drop(key.slice(0, cut), key.slice(cut + 1))
        }
        recent.clear()
    })

    return {
        topics: {},
        meta: {},
        prompts: {},

        dispatch,

        refreshHistory,

        adoptTurn: (agentId, topicId, id, text, audio) => {
            const key = topicKey(agentId, topicId)
            // Only into a topic this page is drawing: an utterance from another conversation has
            // no thread here to appear in.
            if (!get().topics[key]) return
            update(key, (s) => reduce(s, { type: 'adopt', id, text, audio, now: new Date().toISOString() }))
        },

        dropAdopted: (agentId, topicId, id) => {
            const key = topicKey(agentId, topicId)
            if (!get().topics[key]) return
            update(key, (s) => reduce(s, { type: 'unadopt', id }))
        },

        open: async (agentId, topicId, channel = CHANNEL) => {
            const key = topicKey(agentId, topicId)
            // Two channels can hold the same topic id (two apps' schedule conversations with
            // one driver): what is held for the other one is not this conversation.
            const held = channels.get(key)
            if (held !== undefined && held !== channel) drop(agentId, topicId)
            away.delete(key)
            if (get().meta[key]?.loaded) return
            const mine = Symbol()
            opening.set(key, mine)
            channels.set(key, channel)
            const cached = recall(leftKey(key, channel))
            const drawn = new Set(cached?.entries.map((e) => e.uid))
            update(key, (s) => (s.session.agent_id ? s : { ...emptyTopic({ agent_id: agentId, channel, topic: topicId }), ...cached }))

            void refreshPrompts(agentId, topicId)
            const [history, detail, files, scripts, workers] = await Promise.allSettled([
                topicHistory(agentId, topicId, { limit: PAGE, channel }),
                topicDetail(agentId, topicId, channel),
                topicFiles(agentId, topicId, 0, 100, channel),
                topicDetachedScripts(agentId, topicId, channel),
                topicSubagents(agentId, topicId, channel),
            ])
            if (opening.get(key) !== mine) return
            if (history.status === 'fulfilled') {
                const entries = history.value ?? []
                // The page read replaces the cached one: merged, what was deleted meanwhile would stay.
                update(key, (s) => {
                    const base = cached
                        ? { ...s, entries: s.entries.filter((e) => !drawn.has(e.uid)), context: null, error: null }
                        : s
                    return reduce(base, { type: 'history', entries })
                })
                setMeta(key, { exhausted: entries.length < PAGE })
            }
            if (detail.status === 'fulfilled' && detail.value?.is_thinking) {
                update(key, (s) => reduce(s, { type: 'busy', thinking: true }))
            }
            if (files.status === 'fulfilled') {
                update(key, (s) => reduce(s, { type: 'files', files: files.value.items }))
            }
            if (scripts.status === 'fulfilled') {
                update(key, (s) => reduce(s, { type: 'scripts', scripts: scripts.value ?? [] }))
            }
            if (workers.status === 'fulfilled') {
                update(key, (s) => reduce(s, { type: 'workers', workers: workers.value ?? [] }))
            }
            const kept = left.get(leftKey(key, channel))
            left.delete(leftKey(key, channel))
            // An idle conversation has nothing waiting: it was stored, or an abort dropped it.
            const idle = detail.status === 'fulfilled' && !detail.value?.is_thinking
            if (kept && !idle) update(key, (s) => reduce(s, { type: 'waiting', ...kept }))
            setMeta(key, { loaded: true })

            useConnection.getState().open(agentId, topicId, {
                onFrame: (raw) => {
                    // A live voice frame is the session's, not the transcript's.
                    if (forwardLiveVoiceFrame(agentId, topicId, raw)) return
                    const frame = classifyFrame(raw)
                    if (!frame) return
                    // An agent's reply arrived (a streamed step or an error is not one).
                    if (frame.kind === 'response') {
                        const content = frame.response.content
                        const reply = typeof content === 'object' && ('message' in content || 'audio_reply' in content)
                        // Open in both windows, it sounds once: in the island.
                        const { history_uid: uid } = frame.response
                        if (reply && speakNext.delete(key) && 'message' in content && uid && !onLiveVoice(agentId, topicId)) {
                            // Does nothing for an agent that speaks on the server, whose reply has its recording.
                            void recordReply(agentId, topicId, uid, content.message.content).catch(() =>
                                toast.error('No spoken reply', 'The agent’s voice didn’t work on this computer.')
                            )
                        }
                        if (reply && (isIsland || !isInIsland(useCompanion.getState().status, agentId, topicId))) playNotify()
                    }
                    if (frame.kind === 'client_host') return remoteFrame(agentId, topicId, frame.host)
                    if (frame.kind === 'client' && 'client_error' in frame.frame && remoteError(agentId, topicId, frame.frame.client_error)) return
                    if (frame.kind === 'client' && 'client_tool_cancelled' in frame.frame) {
                        cancelCall(key, frame.frame.client_tool_cancelled.call_id)
                    }
                    // The agent stored a message this page was drawing as waiting: the wait is over.
                    if (frame.kind === 'history_entry' && frame.entry.content.Request) {
                        dispatch(agentId, topicId, { type: 'sent', request: frame.entry.content.Request })
                    }
                    // A call for a tool this client declared: run it here and answer on this socket.
                    if (frame.kind === 'client' && 'client_tool_call' in frame.frame && frame.frame.client_tool_call.answer) {
                        const call = frame.frame.client_tool_call
                        const send = (payload: object) => useConnection.getState().send(agentId, topicId, payload)
                        // Another device's message reaches only what remote mode lends, checked here as well.
                        const allowed = !call.lent || (isHosting(agentId, topicId) && !!findClientTool(call.category, call.tool, key)?.device?.remote)
                        if (!allowed) {
                            send({ client_tool_result: { call_id: call.call_id, error: 'remote_off: this computer does not lend that tool' } })
                        } else {
                            // A lent call is never deferred, whatever the tool says.
                            const deferrable = !call.lent && !!findClientTool(call.category, call.tool, key)?.definition.deferrable
                            const signal = beginCall(key, call.call_id, !!call.lent, deferrable)
                            void handleClientCall(call, {
                                signal,
                                lent: !!call.lent,
                                callId: call.call_id,
                                agentId,
                                topicId,
                                sendEvent: (text, data) => get().clientEvent(agentId, topicId, text, data, call.call_id),
                                saveState: (state) => get().saveClientState(agentId, topicId, call.call_id, state),
                            }).then((answer) => {
                                endCall(key, call.call_id)
                                // Nobody waits for the answer of a cancelled call.
                                if (!signal.aborted) send({ client_tool_result: { call_id: call.call_id, ...answer } })
                            })
                        }
                    }
                    // A new page version to check off-screen: the verifier runs it.
                    if (frame.kind === 'ui_verify') {
                        useUiVerify.getState().add({ ...frame, agentId, topicId, channel: channelOf(agentId, topicId) })
                        return
                    }
                    dispatch(agentId, topicId, { type: 'frame', frame, now: new Date().toISOString() })
                    // Checked once the whole frame is applied: between a waiting message being
                    // stored and its turn starting, the topic looks idle for a moment.
                    dropIfDone(agentId, topicId)
                },
                // After a drop, what happened meanwhile is read back, not replayed.
                onOpen: (reopened) => {
                    if (!reopened) return
                    remoteReconnected(agentId, topicId)
                    void refreshHistory(agentId, topicId)
                    topicDetail(agentId, topicId, channelOf(agentId, topicId))
                        .then((d) => {
                            if (!get().topics[key]) return
                            update(key, (s) => reduce(s, { type: 'busy', thinking: !!d?.is_thinking }))
                            // What was waiting on a server that is now idle will not be run.
                            if (!d?.is_thinking && away.has(key) && !holdsSocket(agentId, topicId)) drop(agentId, topicId)
                        })
                        .catch(() => {})
                    topicDetachedScripts(agentId, topicId, channelOf(agentId, topicId))
                        .then((scripts) => get().topics[key] && update(key, (s) => reduce(s, { type: 'scripts', scripts: scripts ?? [] })))
                        .catch(() => {})
                    topicSubagents(agentId, topicId, channelOf(agentId, topicId))
                        .then((workers) => get().topics[key] && update(key, (s) => reduce(s, { type: 'workers', workers: workers ?? [] })))
                        .catch(() => {})
                },
            }, channelOf(agentId, topicId))
        },

        close: (agentId, topicId) => {
            const key = topicKey(agentId, topicId)
            if (get().meta[key]?.loaded && (busy(get().topics[key]) || holdsSocket(agentId, topicId))) {
                if (!away.has(key)) away.set(key, [])
                return
            }
            drop(agentId, topicId)
        },

        forget: (agentId, topicId, channel = CHANNEL) => {
            const key = topicKey(agentId, topicId)
            recent.delete(leftKey(key, channel))
            // Still on screen: closing it must not keep it again.
            if (get().meta[key] && channelOf(agentId, topicId) === channel) setMeta(key, { loaded: false })
        },

        send: (agentId, topicId, text, attachments, spoken, choice, queue, references, hostSkills = []) => {
            releaseForMessage({ agentId, topicId }, busy(get().topics[topicKey(agentId, topicId)]))
            const id = String(nextId++)
            // Sent whether or not a turn is running: the agent queues it the same way, and a
            // message held in this tab is gone the moment the page is left. The wait is drawn
            // until the server stores it (`sent`, or the next history read).
            const frame = { ...request({ chat: askForHostSkill(text, hostSkills) }, attachments, spoken, choice, references), ...(queue ? { queue: true } : {}) }
            const sent = useConnection.getState().send(agentId, topicId, frame)
            if (sent && spoken) speakNext.add(topicKey(agentId, topicId))
            if (sent) dispatch(agentId, topicId, { type: 'send', id, text, attachments: attachments as never, spoken, references, now: frame.timestamp })
            return sent
        },

        sendNow: (agentId, topicId, sentAt) => {
            const sent = useConnection.getState().send(agentId, topicId, { send_now: { request_timestamp: sentAt } })
            dispatch(agentId, topicId, { type: 'send_now', sentAt, failed: !sent })
        },

        sendAudio: (agentId, topicId, attachment, choice, references, words) => {
            // A recording is a message like any other: it goes now, and waits its turn at the agent.
            releaseForMessage({ agentId, topicId }, busy(get().topics[topicKey(agentId, topicId)]))
            const frame = { ...request({ audio_chat: [attachment, words ?? null] } as never, undefined, undefined, choice, references), expect_audio_reply: true }
            const sent = useConnection.getState().send(agentId, topicId, frame)
            if (sent) {
                speakNext.add(topicKey(agentId, topicId))
                dispatch(agentId, topicId, {
                    type: 'send',
                    id: String(nextId++),
                    text: '',
                    attachments: [attachment as never],
                    references,
                    now: frame.timestamp,
                })
            }
            return sent
        },

        react: (agentId, topicId, uid, emoji, action) => {
            useConnection.getState().send(agentId, topicId, { reaction: { message_uid: uid, emoji, action } })
        },

        clientEvent: (agentId, topicId, text, data, sourceCallId, page, attachments) => {
            const content = { client_event: { text, data, source_call_id: sourceCallId, page } } as VizierRequestContent
            const frame = request(content, attachments)
            // A click inside a page the agent drew is a request like any other: queued at the
            // agent if it is busy, not dropped here.
            if (useConnection.getState().send(agentId, topicId, frame)) {
                dispatch(agentId, topicId, { type: 'send', id: String(nextId++), text, now: frame.timestamp })
            }
        },

        savePageState: (agentId, topicId, pageId, state) => {
            // The frame already holds it; the server's `ui_page_state` brings it to every tab,
            // this one included (the frame ignores its own echo).
            useConnection.getState().send(agentId, topicId, { ui_page_state: { page_id: pageId, state } })
        },

        answerQuestions: (agentId, topicId, answer) => {
            const content = { question_answer: answer } as VizierRequestContent
            const frame = request(content)
            if (useConnection.getState().send(agentId, topicId, frame)) {
                // Drawn at once as the person's message; the stored request, with the server's own
                // summary, replaces it when it arrives.
                dispatch(agentId, topicId, {
                    type: 'send',
                    id: String(nextId++),
                    text: answer.declined ? 'Dismissed the questions.' : 'Answered the questions.',
                    now: frame.timestamp,
                })
            }
        },

        answerSensitive: (agentId, topicId, askId, value) => {
            useConnection
                .getState()
                .send(agentId, topicId, { sensitive_input_answer: value === null ? { ask_id: askId, decline: true } : { ask_id: askId, value } })
        },

        saveClientState: (agentId, topicId, callId, state) => {
            useConnection.getState().send(agentId, topicId, { client_call_state: { call_id: callId, state } })
        },

        command: (agentId, topicId, command) => {
            const now = new Date().toISOString()
            if (!useConnection.getState().send(agentId, topicId, request({ command }))) return
            // Drawn where it was run, so it shows at once instead of only after a reload: the
            // abort where it happened (a message sent next lands below the trail it ended), and
            // checkpoint/lobotomy as the line they are.
            if (command === 'abort') dispatch(agentId, topicId, { type: 'abort', now })
            else dispatch(agentId, topicId, { type: 'command', command, now })
        },

        loadThrough: async (agentId, topicId, mark) => {
            const key = topicKey(agentId, topicId)
            const entries = get().topics[key]?.entries ?? []
            if (entries.some((e) => e.uid === mark.uid)) return
            const oldest = entries.find((e) => !e.uid.startsWith('live-'))
            if (!oldest || get().meta[key]?.loadingOlder) return
            setMeta(key, { loadingOlder: true })
            try {
                // Everything from the prompt to the oldest entry held, so the page stays whole.
                const older: ChatMessage[] =
                    (await topicHistory(agentId, topicId, {
                        before: oldest.timestamp,
                        before_seq: oldest.seq,
                        since: mark.timestamp,
                        since_seq: mark.seq,
                        channel: channelOf(agentId, topicId),
                    })) ?? []
                update(key, (s) => reduce(s, { type: 'history', entries: older, position: 'older' }))
                setMeta(key, { loadingOlder: false })
            } catch {
                setMeta(key, { loadingOlder: false })
            }
        },

        loadOlder: async (agentId, topicId) => {
            const key = topicKey(agentId, topicId)
            const meta = get().meta[key]
            const oldest = get().topics[key]?.entries.find((e) => !e.uid.startsWith('live-'))
            if (!oldest || meta?.exhausted || meta?.loadingOlder) return
            setMeta(key, { loadingOlder: true })
            try {
                const older: ChatMessage[] =
                    (await topicHistory(agentId, topicId, {
                        before: oldest.timestamp,
                        before_seq: oldest.seq,
                        limit: PAGE,
                        channel: channelOf(agentId, topicId),
                    })) ?? []
                update(key, (s) => reduce(s, { type: 'history', entries: older, position: 'older' }))
                setMeta(key, { exhausted: older.length < PAGE, loadingOlder: false })
            } catch {
                setMeta(key, { loadingOlder: false })
            }
        },
    }
})
