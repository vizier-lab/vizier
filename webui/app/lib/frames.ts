// The pure turn reducer: `(TopicState, Action) → TopicState` (data-model §3). Everything a
// topic's page needs comes out of it, and nothing in it touches the network or the clock, so
// it is unit-tested without a browser.
//
// The running trail is built from `history_entry` frames merged by uid, never from
// `thinking`/`tool_choice`: those only set the live label. That is what lets a page reopened
// mid-turn, or a second tab, draw the same trail as the tab that sent the message.

import { asTyped } from './hostSkills'
import { referenceMetadata, type Reference } from './references'
import type {
    DetachedScriptSnapshot,
    SubagentSnapshot,
    ChatMessage,
    Frame,
    ClientFrame,
    QuestionRefusal,
    QuestionSetUpdate,
    VizierRequestContent,
    SensitiveAsk,
    SessionFileRecord,
    VizierAttachment,
    VizierResponseContent,
    WebSocketResponse,
} from '../api/frames'
import { applyClientOutcome, applyClientState, appendClientCall, mergeEntries, REACT_TOOL } from './trail'

export type Phase = 'idle' | 'thinking' | 'working'

/**
 * A message sent while a turn was running. It has already gone to the agent, which queues it;
 * this is only the drawing, held until the server stores it as a request. No read returns it
 * before then, so the turn store keeps it when its conversation is left. A reload of the whole
 * page still forgets the drawing, not the message.
 */
export interface QueuedMessage {
    id: string
    text: string
    attachments?: VizierAttachment[]
    spoken?: boolean
    /** A live voice utterance's recording; its transcript is `text`, empty until recognised. */
    recording?: VizierAttachment
    /** What it is about. */
    references?: Reference[]
    /** When it was sent, to pair it with the stored request that ends the wait. */
    sentAt?: string
    /** Send now was pressed: the agent is about to read it. */
    sending?: boolean
    /** Sending it now did not reach the agent: it is still waiting. */
    nowFailed?: boolean
}

/** Whether a waiting message can be read at once. A skill has to start a turn of its own, and a
 * spoken message waits for one. */
export const canSendNow = (q: QueuedMessage) => !q.sending && !q.spoken && !!q.sentAt && !/^\s*\/[a-z]/i.test(storedText(q.text))

/** The text the server stores for a message sent as typed: `/queue` is read as the queue flag and
 * removed on receipt, so that is what a waiting row is matched against. */
export function storedText(text: string): string {
    const match = /^\s*\/queue(?:@\S+)?(?:\s+([\s\S]*))?$/i.exec(text)
    return match ? (match[1] ?? '').trim() : text
}

export interface TopicError {
    kind: string
    message: string
}

export interface TopicState {
    /** History entries in stored order, merged by uid. Synthetic ones have a `live-` uid. */
    entries: ChatMessage[]
    phase: Phase
    /** "Archivist is running execute_python…" — from `tool_choice` only. */
    label: string | null
    /** Sent while a turn ran, waiting for the agent to store it as a request. */
    queued: QueuedMessage[]
    /** Detached scripts of the topic by id; a final one stays for the panel's Done tab. */
    scripts: Record<string, DetachedScriptSnapshot>
    /** Workers the topic hired, by id; a final one stays for the panel. */
    workers: Record<string, SubagentSnapshot>
    /** Newest first. */
    files: SessionFileRecord[]
    /** From the latest reply's stats: feeds the context ring. */
    context: { used: number; window: number } | null
    error: TopicError | null
    /** The latest reply carried on after a restart. */
    resumed: boolean
    /** The person stopped the turn that was running. */
    stopped: boolean
    /** A message the server refused, kept for its notice until the next one is sent. */
    unsent: { reason: string; text: string } | null
    /** The generated title, once the server sends it; the topic list's copy is older. */
    title: string | null
    session: ChatMessage['vizier_session']
    /** Sensitive-input asks open on this conversation, by ask id. The dialog shows the oldest. */
    asks: Record<string, SensitiveAsk>
    /** The latest refusal of an answer to each question set, so its card names the question. */
    refusals: Record<string, QuestionRefusal>
    /** Pages' state saved in another tab, by page id, newest seq kept. */
    pageStates: Record<string, { state: unknown; seq: number }>
}

export type Action =
    | { type: 'frame'; frame: Frame; now?: string }
    | { type: 'history'; entries: ChatMessage[]; position?: 'latest' | 'older' }
    | { type: 'busy'; thinking: boolean }
    | { type: 'send'; id: string; text: string; attachments?: VizierAttachment[]; spoken?: boolean; references?: Reference[]; now?: string }
    /**
     * A turn nobody in this tab started, drawn in the thread the moment it is heard (a live voice
     * utterance). It is a stand-in like `send`'s: the stored request replaces it through
     * `coveredByStored`, so a later history read leaves one entry and not two.
     */
    | { type: 'adopt'; id: string; text: string; now?: string; audio?: VizierAttachment }
    /** A drawn live voice utterance that was never sent (too short, not understood): it goes. */
    | { type: 'unadopt'; id: string }
    | { type: 'dequeue' }
    /** The server stored a request this page was drawing as waiting. */
    | { type: 'sent'; request: StoredRequest }
    /** A queued message was sent now, or (`failed`) could not be. */
    | { type: 'send_now'; sentAt?: string; failed?: boolean }
    /** What was still waiting when the conversation was left; `held` are the entries it had then. */
    | { type: 'waiting'; queued: QueuedMessage[]; held: ReadonlySet<string> }
    | { type: 'abort'; now?: string }
    /** `/checkpoint` or `/lobotomy`, drawn where it was run; the turn carries on behind it. */
    | { type: 'command'; command: 'checkpoint' | 'lobotomy'; now?: string }
    | { type: 'files'; files: SessionFileRecord[] }
    | { type: 'scripts'; scripts: DetachedScriptSnapshot[] }
    | { type: 'workers'; workers: SubagentSnapshot[] }

export const isLive = (entry: ChatMessage) => entry.uid.startsWith('live-')

export function emptyTopic(session: ChatMessage['vizier_session'] = { agent_id: '', channel: '', topic: '' }): TopicState {
    return {
        entries: [],
        phase: 'idle',
        label: null,
        queued: [],
        scripts: {},
        workers: {},
        files: [],
        context: null,
        error: null,
        resumed: false,
        stopped: false,
        unsent: null,
        title: null,
        session,
        asks: {},
        refusals: {},
        pageStates: {},
    }
}

const live = (state: TopicState, uid: string, timestamp: string, content: ChatMessage['content']): ChatMessage => ({
    uid: `live-${uid}`,
    timestamp,
    vizier_session: state.session,
    content,
    serverUid: false,
})

function requestEntry(state: TopicState, id: string, text: string, now: string, attachments?: VizierAttachment[], references?: Reference[]): ChatMessage {
    const metadata = referenceMetadata(references)
    return live(state, `req-${id}`, now, {
        Request: { timestamp: now, user: '', content: { chat: text }, ...(attachments?.length ? { attachments } : {}), ...(metadata ? { metadata } : {}) },
    })
}

/** The `client_error` codes that refuse an answer to a question set. */
const QUESTION_ERRORS = new Set(['question_not_open', 'invalid_answer', 'answer_too_large', 'rate_limited', 'question_not_found', 'question_not_recorded'])

function withoutKey<T>(record: Record<string, T>, key: string): Record<string, T> {
    if (!(key in record)) return record
    const { [key]: _gone, ...rest } = record
    return rest
}

/** A set's state, answers and answerer, as the server last said. Nothing else about the entry changes. */
function applyQuestionUpdate(entries: ChatMessage[], update: QuestionSetUpdate): ChatMessage[] {
    return entries.map((entry) => {
        const set = entry.content.QuestionSet
        if (!set || set.set_id !== update.set_id) return entry
        return {
            ...entry,
            content: {
                ...entry.content,
                QuestionSet: { ...set, state: update.state, answers: update.answers ?? null, answerer: update.answerer ?? null },
            },
        }
    })
}

/** The turn ended: nothing is running and the label goes. */
const idle = (state: TopicState): TopicState => ({ ...state, phase: 'idle', label: null })

function replyEntry(state: TopicState, response: WebSocketResponse): ChatMessage {
    const uid = response.history_uid ?? `reply-${response.timestamp}`
    return {
        uid: response.history_uid ?? `live-${uid}`,
        timestamp: response.timestamp,
        vizier_session: state.session,
        content: { Response: { timestamp: response.timestamp, content: response.content, attachments: response.attachments, resumed: response.resumed } },
        serverUid: response.history_uid !== undefined,
    }
}

function statsOf(content: VizierResponseContent) {
    if (typeof content !== 'object' || content === null) return undefined
    if ('message' in content) return content.message.stats
    if ('audio_reply' in content) return content.audio_reply[2] ?? undefined
    return undefined
}

/** The ring's reading from the newest stored reply that has one, so a reopened topic shows it before the next reply. */
function contextOfHistory(entries: ChatMessage[]): TopicState['context'] {
    for (let i = entries.length - 1; i >= 0; i--) {
        const content = entries[i].content
        const reply = typeof content === 'object' && content !== null && 'Response' in content ? content.Response : undefined
        if (!reply) continue
        const stats = statsOf(reply.content)
        if (stats?.current_context_size && stats.context_window) return { used: stats.current_context_size, window: stats.context_window }
    }
    return null
}

/**
 * The error the conversation last ended on, read from what is stored: the server saves a failed
 * turn's error as its reply, so a reopened topic shows the notice the live frame showed. Anything
 * said after it (a request, a reply, a command) means it is behind the conversation.
 */
function errorOfHistory(entries: ChatMessage[]): TopicError | null {
    for (let i = entries.length - 1; i >= 0; i--) {
        const content = entries[i].content
        if (typeof content !== 'object' || content === null) continue
        if ('Request' in content || 'Command' in content || 'Checkpoint' in content) return null
        if (!('Response' in content) || !content.Response) continue
        const reply = content.Response.content
        if (typeof reply === 'object' && reply !== null && 'error' in reply) {
            return { kind: reply.error.kind, message: reply.error.message }
        }
        return null
    }
    return null
}

type ClientError = Extract<ClientFrame, { client_error: unknown }>['client_error']

/** A question set's card says why its answer was refused. */
function refusedAnswer(state: TopicState, error: ClientError): TopicState | null {
    if (!QUESTION_ERRORS.has(error.code) || !error.set_id) return null
    const refusal = { code: error.code, message: error.message, questionId: error.question_id }
    return { ...state, refusals: { ...state.refusals, [error.set_id]: refusal } }
}

/** A refused message was never sent: it leaves the thread, with the turn it seemed to start. */
function refusedMessage(state: TopicState, error: ClientError): TopicState {
    const at = error.request_timestamp
    const drawn = state.entries.find((e) => isLive(e) && e.content.Request?.timestamp === at)
    const waiting = state.queued.find((q) => q.sentAt === at)
    const next: TopicState = {
        ...(drawn ? idle(state) : state),
        entries: state.entries.filter((e) => e !== drawn),
        queued: state.queued.filter((q) => q !== waiting),
    }
    const content = drawn?.content.Request?.content
    const typed = content && typeof content === 'object' && 'chat' in content ? content.chat : ''
    return refusedAnswer(next, error) ?? { ...next, unsent: { reason: error.message, text: waiting?.text ?? typed } }
}

function onResponse(state: TopicState, response: WebSocketResponse, now: string): TopicState {
    const { content } = response

    if (content === 'thinking_start') {
        return { ...state, phase: 'thinking', label: null, error: null, stopped: false, resumed: false }
    }
    if (content === 'empty') return state
    if (content === 'abort') {
        return { ...idle(state), queued: [], stopped: true }
    }
    if (typeof content !== 'object' || content === null) return state

    if ('thinking' in content) return { ...state, phase: 'working' }
    // A reaction is seen on its message, so it is not named as work in progress.
    if ('tool_choice' in content && content.tool_choice.name === REACT_TOOL) return { ...state, phase: 'working' }
    if ('tool_choice' in content) return { ...state, phase: 'working', label: content.tool_choice.name }
    if ('tool_response' in content) return { ...state, phase: 'working', label: null }

    if ('checkpoint' in content) {
        const entry = live(state, `checkpoint-${response.timestamp}`, response.timestamp, {
            Checkpoint: content.checkpoint.handover ?? undefined,
        })
        // A checkpoint reply ends the turn that wrote it. A `/checkpoint` sent from another
        // socket (the dream cycle's pre-checkpoint, a scheduled run) arrives here with nothing
        // else to close the turn, and a trail left live never ends.
        return { ...idle(state), entries: mergeEntries(state.entries, [entry]) }
    }

    if ('message' in content || 'audio_reply' in content) {
        const stats = statsOf(content)
        const entry = replyEntry(state, response)
        const context =
            stats?.current_context_size && stats.context_window
                ? { used: stats.current_context_size, window: stats.context_window }
                : state.context
        return {
            ...idle(state),
            entries: mergeEntries(state.entries, [entry]),
            context,
            resumed: response.resumed === true,
            error: null,
        }
    }

    if ('error' in content) {
        const entry = replyEntry(state, response)
        return {
            ...idle(state),
            entries: mergeEntries(state.entries, [entry]),
            error: { kind: content.error.kind, message: content.error.message },
        }
    }
    void now
    return state
}

export function reduce(state: TopicState, action: Action): TopicState {
    switch (action.type) {
        case 'frame': {
            const { frame } = action
            const now = action.now ?? new Date(0).toISOString()
            switch (frame.kind) {
                case 'response':
                    return onResponse(state, frame.response, now)
                case 'history_entry': {
                    // A step of a turn nobody here started (a woken report, another tab) makes
                    // the topic busy.
                    const busy = state.phase === 'idle' && !frame.entry.content.Response && !frame.entry.content.Checkpoint && !frame.entry.content.Command
                    // A stored request replaces the stand-in drawn for it when it was sent, in the
                    // stand-in's place: appended, it would land after the steps already shown.
                    const standIn = frame.entry.content.Request
                        ? state.entries.findIndex((e) => isLive(e) && e.content.Request && coveredByStored(e, [frame.entry]))
                        : -1
                    // A stored command replaces the copy drawn when it was typed. Matched by name
                    // alone: the server stores it when it runs, which can be well after it was typed.
                    const command = frame.entry.content.Command
                    const base =
                        standIn >= 0 && !state.entries.some((e) => e.uid === frame.entry.uid)
                            ? state.entries.map((e, i) => (i === standIn ? frame.entry : e))
                            : frame.entry.content.Request
                              ? state.entries.filter((e) => !(isLive(e) && e.content.Request && coveredByStored(e, [frame.entry])))
                              : command !== undefined
                                ? withoutStandIn(state.entries, (e) => isLive(e) && e.content.Command === command)
                                : frame.entry.content.Checkpoint !== undefined
                                  ? withoutStandIn(state.entries, (e) => isLive(e) && e.content.Checkpoint !== undefined)
                                  : state.entries
                    return {
                        ...state,
                        phase: busy ? 'working' : state.phase,
                        entries: mergeEntries(base, [frame.entry]),
                    }
                }
                case 'detached_script':
                    return { ...state, scripts: { ...state.scripts, [frame.script.id]: frame.script } }
                case 'subagent':
                    return { ...state, workers: { ...state.workers, [frame.worker.id]: frame.worker } }
                case 'reactions':
                    return {
                        ...state,
                        entries: state.entries.map((e) =>
                            e.uid === frame.messageUid ? { ...e, reactions: frame.reactions } : e
                        ),
                    }
                case 'reaction_error':
                    return state
                case 'title':
                    return { ...state, title: frame.title }
                case 'session_file': {
                    const rest = state.files.filter((f) => f.id !== frame.file.id)
                    return { ...state, files: [frame.file, ...rest] }
                }
                case 'question_set':
                    return {
                        ...state,
                        entries: applyQuestionUpdate(state.entries, frame.update),
                        // A set that closed has nothing left to refuse.
                        refusals: withoutKey(state.refusals, frame.update.set_id),
                    }
                case 'sensitive_ask':
                    return { ...state, asks: { ...state.asks, [frame.ask.ask_id]: frame.ask } }
                case 'ui_page_verified':
                    return {
                        ...state,
                        entries: state.entries.map((e) =>
                            e.content.UiPage?.page_id === frame.pageId && e.content.UiPage.version === frame.version
                                ? { ...e, content: { ...e.content, UiPage: { ...e.content.UiPage, verification: frame.verification } } }
                                : e
                        ),
                    }
                case 'ui_page_state': {
                    const held = state.pageStates[frame.pageId]
                    if (held && held.seq >= frame.stateSeq) return state
                    return { ...state, pageStates: { ...state.pageStates, [frame.pageId]: { state: frame.state, seq: frame.stateSeq } } }
                }
                case 'sensitive_ask_closed':
                    return { ...state, asks: withoutKey(state.asks, frame.askId) }
                case 'client': {
                    const f = frame.frame
                    if ('client_error' in f && f.client_error.code === 'send_now_failed') {
                        return reduce(state, { type: 'send_now', sentAt: f.client_error.request_timestamp, failed: true })
                    }
                    if ('client_error' in f && f.client_error.request_timestamp) return refusedMessage(state, f.client_error)
                    // The ask is gone on the server (answered elsewhere, timed out): so is its dialog.
                    if ('client_error' in f && f.client_error.code === 'sensitive_ask_not_open' && f.client_error.call_id) {
                        return { ...state, asks: withoutKey(state.asks, f.client_error.call_id) }
                    }
                    if ('client_error' in f) return refusedAnswer(state, f.client_error) ?? state
                    if ('client_tool_call' in f) {
                        return { ...state, entries: appendClientCall(state.entries, f.client_tool_call, state.session, action.now) }
                    }
                    if ('client_tool_outcome' in f) {
                        return { ...state, entries: applyClientOutcome(state.entries, f.client_tool_outcome) }
                    }
                    if ('client_call_state' in f) {
                        return { ...state, entries: applyClientState(state.entries, f.client_call_state) }
                    }
                    return state
                }
            }
            return state
        }

        case 'history': {
            // What the server stored replaces the stand-ins drawn while the turn ran, and
            // keeps its own order: a page of older entries goes above what is held, the
            // newest page replaces its own span of it, in place.
            const stored = action.entries
            if (action.position === 'older') {
                const held = state.entries.filter((e) => !isLive(e))
                const have = new Set(held.map((e) => e.uid))
                const keptLive = state.entries.filter(
                    (e) => isLive(e) && !stored.some((s) => s.uid === e.uid) && !coveredByStored(e, stored)
                )
                const merged = [...stored.filter((e) => !have.has(e.uid)), ...held]
                return { ...state, entries: keptLive.length ? [...merged, ...keptLive] : merged }
            }
            // A page that already holds the message this page was drawing as waiting means the
            // agent has it: the wait is over, whether or not this tab saw it arrive.
            const answered = state.queued.filter((q) => !stored.some((s) => storesQueued(s, q)))
            return {
                ...state,
                queued: answered,
                context: state.context ?? contextOfHistory(stored),
                entries: mergePage(state.entries, stored),
                // Only an idle topic: a running turn's own frames decide its outcome.
                error: state.error ?? (state.phase === 'idle' ? errorOfHistory(stored) : null),
            }
        }

        case 'busy':
            return action.thinking
                ? { ...state, phase: state.phase === 'idle' ? 'working' : state.phase }
                : idle(state)

        case 'send': {
            const now = action.now ?? new Date(0).toISOString()
            if (state.phase !== 'idle') {
                return {
                    ...state,
                    unsent: null,
                    queued: [
                        ...state.queued,
                        { id: action.id, text: action.text, attachments: action.attachments, spoken: action.spoken, references: action.references, sentAt: action.now },
                    ],
                }
            }
            return {
                ...state,
                phase: 'thinking',
                error: null,
                unsent: null,
                stopped: false,
                entries: mergeEntries(state.entries, [requestEntry(state, action.id, action.text, now, action.attachments, action.references)]),
            }
        }

        case 'adopt': {
            // A live voice turn is submitted by the server, so this tab never sees a `send` and
            // the thread stayed empty until a refresh read it back. Drawn as soon as it is heard:
            // a voice message with its recording, its text filled in by a second `adopt` when the
            // transcript arrives. The stored request replaces it (`coveredByStored`).
            const now = action.now ?? new Date(0).toISOString()
            const uid = `live-req-${action.id}`
            if (state.queued.some((q) => q.id === uid)) {
                return { ...state, queued: state.queued.map((q) => (q.id === uid ? { ...q, text: action.text } : q)) }
            }
            const existing = state.entries.find((e) => e.uid === uid)
            if (existing) {
                const request = existing.content.Request
                if (!request) return state
                const content =
                    'audio_chat' in request.content
                        ? { audio_chat: [request.content.audio_chat[0], action.text || null] as [VizierAttachment, string | null] }
                        : { chat: action.text }
                return {
                    ...state,
                    entries: state.entries.map((e) =>
                        e.uid === uid ? { ...e, content: { ...e.content, Request: { ...request, content } } } : e
                    ),
                }
            }
            // Said while a turn runs, it waits as a typed message does: drawn in the thread here, it
            // would split that turn and keep this place once stored, not where the agent read it.
            if (state.phase !== 'idle') {
                const waiting = { id: uid, text: action.text, recording: action.audio, spoken: true, sentAt: now }
                return { ...state, error: null, queued: [...state.queued, waiting] }
            }
            const entry = requestEntry(state, action.id, action.text, now)
            if (action.audio && entry.content.Request) {
                entry.content.Request.content = { audio_chat: [action.audio, action.text || null] }
            }
            return {
                ...state,
                // The agent is working on it from here, as after a typed send: the activity trail,
                // not the call row, says so. A turn already running keeps its phase.
                phase: 'thinking',
                error: null,
                entries: mergeEntries(state.entries, [entry]),
            }
        }

        case 'unadopt': {
            const uid = `live-req-${action.id}`
            if (state.queued.some((q) => q.id === uid)) return { ...state, queued: state.queued.filter((q) => q.id !== uid) }
            if (!state.entries.some((e) => e.uid === uid)) return state
            const entries = state.entries.filter((e) => e.uid !== uid)
            const runs = entries.some((e) => e.uid.startsWith('live-req-'))
            return { ...state, entries, phase: !runs && state.phase === 'thinking' ? 'idle' : state.phase }
        }

        case 'dequeue': {
            // A queued message is not held here: it went to the agent when it was sent, and the
            // agent queues it. This only clears the drawing's wait once the server has stored
            // it (`sent`), so it stays "swallowed" rather than lost when the page is left.
            const [next, ...rest] = state.queued
            if (!next) return state
            return { ...state, queued: rest }
        }

        case 'sent': {
            // The server stored a message that was waiting: it is history now, not a wait.
            const at = state.queued.findIndex((q) => isRequestOf(action.request, q))
            return at < 0 ? state : { ...state, queued: state.queued.filter((_, i) => i !== at) }
        }

        case 'send_now':
            return {
                ...state,
                queued: state.queued.map((q) => (q.sentAt === action.sentAt ? { ...q, sending: !action.failed, nowFailed: !!action.failed } : q)),
            }

        case 'waiting': {
            // One the agent stored while the person was away is among the entries new since then.
            // The older ones are left out: the same words said before are not this message.
            const since = state.entries.filter((e) => !action.held.has(e.uid))
            const still = action.queued.filter((q) => !since.some((s) => storesQueued(s, q)))
            return { ...state, queued: [...still, ...state.queued] }
        }

        case 'command': {
            // The server records the command as a `Command` entry once it runs; this is the copy
            // drawn the moment it was typed, replaced by the stored one through `coveredByStored`.
            // Unlike an abort it does not end the turn: the checkpoint is written inside it.
            const now = action.now ?? new Date(0).toISOString()
            const entry = live(state, `command-${action.command}-${now}`, now, { Command: action.command })
            return { ...state, entries: mergeEntries(state.entries, [entry]) }
        }

        case 'abort': {
            // The server records the abort as a `Command` entry, and `groupHistory` ends the
            // turn at it: that is where the turn's trail renders. Drawn here the moment it is
            // pressed, so a message sent straight after lands below the trail it ended rather
            // than above it (a reload used to be what put it right).
            const now = action.now ?? new Date(0).toISOString()
            const entry = live(state, `abort-${now}`, now, { Command: 'abort' })
            return { ...idle(state), queued: [], stopped: true, entries: mergeEntries(state.entries, [entry]) }
        }

        case 'files':
            return { ...state, files: action.files }

        case 'scripts':
            return { ...state, scripts: Object.fromEntries(action.scripts.map((s) => [s.id, s])) }
        case 'workers':
            return { ...state, workers: Object.fromEntries(action.workers.map((w) => [w.id, w])) }
    }
}

/** The entries without the first one `matches` picks out. */
function withoutStandIn(entries: ChatMessage[], matches: (entry: ChatMessage) => boolean): ChatMessage[] {
    const at = entries.findIndex(matches)
    return at < 0 ? entries : entries.filter((_, i) => i !== at)
}

/** How far apart a stand-in request and its stored entry can be stamped: the client stamps both within moments, and two real messages are never this close. */
const STAND_IN_WINDOW_MS = 2_000

const stampedNear = (a?: string, b?: string) =>
    Math.abs(Date.parse(a ?? '') - Date.parse(b ?? '')) < STAND_IN_WINDOW_MS

/** What tells one stored request from another. */
type StoredRequest = { content: VizierRequestContent; timestamp?: string; client_timestamp?: string }

/**
 * Whether a stored request is the message drawn as waiting: it carries the time this page gave it.
 * One stored without that time is known by its words when it was typed, since another can be sent
 * within moments of it, and by when it was made when it is stored in another form (a voice
 * message, a page's event).
 */
const isRequestOf = ({ content, timestamp, client_timestamp }: StoredRequest, q: QueuedMessage) => {
    // The server stamps a spoken message and this page its drawing, by clocks that may differ:
    // the recording is what both hold.
    if (q.recording) {
        return typeof content === 'object' && 'audio_chat' in content && JSON.stringify(content.audio_chat[0].content) === JSON.stringify(q.recording.content)
    }
    if (client_timestamp && q.sentAt) return client_timestamp === q.sentAt
    return typeof content === 'object' && 'chat' in content ? asTyped(content.chat) === storedText(q.text) : stampedNear(timestamp, q.sentAt)
}

/** Whether a stored entry is the request of a message drawn as waiting. */
const storesQueued = (entry: ChatMessage, q: QueuedMessage) => {
    const request = entry.content.Request
    return !!request && isRequestOf(request, q)
}

/**
 * A stand-in request/reply/abort is covered once the stored history holds an entry of its kind.
 * A request is matched by content when the person typed it, and by when it was made otherwise: a
 * voice message or a generative-UI event is stored as something other than the `chat` text drawn
 * for it, and a stand-in left uncovered ends up below the reply it started.
 */
function coveredByStored(entry: ChatMessage, stored: ChatMessage[]): boolean {
    if (entry.content.Request) {
        const request = entry.content.Request
        const text = JSON.stringify(request.content)
        return stored.some(
            (s) =>
                s.content.Request &&
                (JSON.stringify(s.content.Request.content) === text || stampedNear(s.content.Request.timestamp, request.timestamp))
        )
    }
    if (entry.content.Response) {
        const ts = entry.content.Response.timestamp
        return stored.some((s) => s.content.Response && s.content.Response.timestamp === ts)
    }
    if (entry.content.Command !== undefined) {
        // The person's abort is drawn the moment it is pressed; the server stores a `Command`
        // entry of its own a moment later, and that one replaces the drawn copy.
        // A command is stored when it runs, which can be well after it was typed (behind a turn).
        return stored.some(
            (s) =>
                s.content.Command === entry.content.Command &&
                Date.parse(s.timestamp ?? '') > Date.parse(entry.timestamp ?? '') - STAND_IN_WINDOW_MS
        )
    }
    return entry.content.Checkpoint !== undefined && stored.some((s) => s.content.Checkpoint !== undefined)
}

/**
 * The newest stored page laid over what is held, in the order the person already sees.
 *
 * The page can predate what is held: a read started when one turn ended can land after the
 * next turn's reply, and laying it over the entries — rather than placing the page before a
 * slice of them and appending the rest — is what keeps that reply below the message it
 * answers. An entry the page carries takes the page's copy where it stands; a stand-in the
 * page covers gives way to it in place; a stand-in it does not cover stays where it is; and an
 * entry nothing holds yet is placed beside the nearest entry of the page that is held, so a
 * `Request` the page brings lands above its own steps instead of after them.
 */
function mergePage(current: ChatMessage[], stored: ChatMessage[]): ChatMessage[] {
    const byUid = new Map(stored.map((entry) => [entry.uid, entry]))
    const out: ChatMessage[] = []
    const shows = (uid: string) => out.some((entry) => entry.uid === uid)

    for (const entry of current) {
        const fresh = byUid.get(entry.uid)
        if (fresh) {
            out.push(fresh)
            continue
        }
        if (isLive(entry)) {
            const cover = stored.find((s) => coveredByStored(entry, [s]))
            if (cover) {
                if (!shows(cover.uid)) out.push(cover)
                continue
            }
        }
        out.push(entry)
    }

    for (let at = 0; at < stored.length; at += 1) {
        const entry = stored[at]
        if (shows(entry.uid)) continue
        // Beside the nearest entry of the page that is here: after the one before it, or
        // before the one after it. A page sharing nothing with what is held goes after it all.
        const preceding = stored.slice(0, at).reverse().find((s) => shows(s.uid))
        const anchor = preceding ?? stored.slice(at + 1).find((s) => shows(s.uid))
        const found = anchor ? out.findIndex((e) => e.uid === anchor.uid) : -1
        out.splice(found < 0 ? out.length : preceding ? found + 1 : found, 0, entry)
    }

    return out
}

