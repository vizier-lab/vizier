import {
    Skeleton,
    AgentHeader,
    AgentReply,
    ReplyCost,
    IconButton,
    DeliveryLine,
    TrailItem,
    ActivityTrail,
    AgentName,
    ChatGreeting,
    DayDivider,
    CheckpointDivider,
    HandoverSummary,
    JumpToLatest,
    LoadMore,
    PromptRuler,
    ReactionMark,
    WorkDivider,
} from '@vizier/design'
import { startTransition, useCallback, useContext, useEffect, useLayoutEffect, useMemo, useRef, useState, type CSSProperties, type ReactNode } from 'react'
import { motion } from 'motion/react'
import { Presence } from '@vizier/design'
import type { ChatMessage, SessionFileRecord, Turn, VizierResponseStats } from '../../api/frames'
import { canSendNow, isLive, type TopicState } from '../../lib/frames'
import {
    isBackgroundReport,
    isDetachedDelivery,
    replyAttachments,
    replyError,
    replySpoken,
    replyStats,
    replyText,
    requestAttachments,
    requestSpoken,
    requestText,
    routeFact,
    replyFooter,
    type ReplyFooter,
    time,
} from '../../lib/messages'
import { parseDelivery } from '../../lib/detached'
import { splitDelivery } from '../../lib/subagents'
import { dayOf, dayTitle } from '../../lib/learning'
import { Focus, Pop } from '../../lib/motion'
import { Sent } from '../../lib/sendMotion'
import { prose, quote, referencesOf } from '../../lib/references'
import { isWaiting } from '../../lib/browser/cards'
import { usePrices } from '../../lib/prices'
import { blockDurationMs, groupHistory, lastBlockOf, onlyReacted, orderTurnsBySent, outcomeDurationMs } from '../../lib/trail'
import { PersonMessage } from './PersonMessage'
import { shownSender } from '../../lib/connect'
import { useAction } from '../../stores/actions'
import { useApps } from '../../stores/apps'
import { useSession } from '../../stores/session'
import { Markdown } from '../shared/Markdown'
import { PendingAudio, ReplyMedia } from './ReplyMedia'
import { Reactions } from './Reactions'
import { Arrivals, Trail } from './Trail'
import { FileStrip, type StripFile } from '../shared/FileStrip'
import { drawingIn, filesByTrail, trailKey } from '../../lib/sessionFiles'
import { DetachedSource } from './detachedSource'
import { QuoteSelection } from './QuoteSelection'
import { SentReferences } from './SentReferences'
import { ReferringContext } from '../shared/references'
import { collectEntityLinks, EntityBroken, rewriteEntityLinks } from '../../lib/entityLinks'
import { useLinkTargets } from '../../stores/linkTargets'
import { statsNameKey, useStatsNames } from '../../lib/modelNames'
import { currentPrompt, markTime, promptIndex, waitingUid, withWaiting, type PromptMark, type HistoryPoint } from '../../lib/prompts'

/** A file the agent saved while it worked, as a card. */
const savedFile = (f: SessionFileRecord): StripFile => ({ key: f.id, name: f.filename, size: f.size, mimeType: f.mime_type, path: `/files/${f.file_id}` })

type Props = {
    /** A call is running here and its replies are read aloud: the newest draws as a waiting player. */
    liveReplies?: boolean
    /** The call is speaking the newest reply now, so the reply's card plays along. */
    liveSpeaking?: boolean
    /** The conversation, so a delivered script's row can read its record. */
    topicId?: string
    state: TopicState
    /** `live`: the agent is up (live or running), which lights its sigil's dot. */
    agent: { id: string; name: string; live?: boolean; image?: string }
    /** The history is still being read: nothing yet does not mean nothing was said. */
    loading?: boolean
    /** What an empty topic opens with. */
    greeting?: string
    /** The line under it; "Nothing sent yet" by default. */
    greetingMeta?: string
    /** Under it: another way to begin. */
    greetingAction?: ReactNode
    /** Older history can still be loaded above. */
    hasOlder: boolean
    /** Height of the composer floating over the bottom of the list, which the content scrolls clear of. */
    bottomInset?: number
    /** The height of the header floating over the top of the list. */
    topInset?: number
    /** Room kept free at the right edge for a panel floating over the list. */
    insetRight?: number
    /** The chat is narrow on a wide screen: tighter sides and no prompt ruler (Alt+↑/↓ still steps). */
    compact?: boolean
    /** Told the width of the list's scroll bar, so what floats over the list can centre on the same column. */
    onScrollbarWidth?: (px: number) => void
    /** Told whether the list is away from its top, so the header over it can stand out. */
    onScrolled?: (scrolled: boolean) => void
    /** The height of the header it goes out behind once scrolled. Without one, nothing does. */
    meltAt?: number
    loadingOlder: boolean
    onLoadOlder: () => void
    onReact: (uid: string, emoji: string, action: 'added' | 'removed') => void
    /** Send a queued message into the turn in progress, by the time it was sent at. */
    onSendNow?: (sentAt: string | undefined) => void
    /** The notice under the last reply when the turn ended in an error. */
    error?: ReactNode
    /** Client tool calls a turn made, drawn inside its reply. */
    clientCalls?: (turn: Turn, running: boolean) => ReactNode
    /** Client tool views that sit under a stretch of a turn's work, by the block they follow. */
    trailCalls?: (turns: Turn[], turn: Turn, running: boolean) => Map<number, ReactNode[]>
    /** The question sets the turn asked, drawn after its reply text. */
    questions?: (turn: Turn) => ReactNode
    /** The page versions the turn drew, drawn as its reply. */
    pages?: (turn: Turn) => ReactNode
    /** A Discord or Telegram conversation: people's messages carry their own names, not "You". */
    byPlatformName?: boolean
    /** Every prompt the person sent, as the server lists them: the prompt ruler's marks. */
    prompts?: PromptMark[]
    /** Load the history back to an entry that is not on the page yet, to jump to it. */
    onLoadThrough?: (mark: HistoryPoint) => Promise<void>
    /** An entry to open the conversation at, from a search result. `time` is when it was written,
     * where that is known. Pass it once the history has loaded. */
    jump?: { uid: string; time?: string }
    /** The jump was made, or the entry is gone. */
    onJumped?: () => void
}

function stopTime(entry: ChatMessage | undefined) {
    return entry?.timestamp ? time(entry.timestamp) : ''
}

/** The commands that draw their own line; `abort` is named by the line that says the agent stopped. */
function isCommand(command: string): command is 'checkpoint' | 'lobotomy' {
    return command === 'checkpoint' || command === 'lobotomy'
}

const SKELETON_AFTER = 150

/** How many of the newest items a conversation opens with; the rest are drawn right after. */
const FIRST_DRAWN = 10

/** One shared empty set: a context value that is a fresh object re-renders on every call. */
const NO_BROKEN: ReadonlySet<string> = new Set()

/**
 * Whether this checkpoint is the one `/lobotomy` saves. The engine stores the command and then
 * a checkpoint with no handover (`run_lobotomy`), so the command directly above it is what tells
 * the two resets apart — a `/checkpoint` whose handover generation failed looks the same
 * otherwise.
 */
function lobotomyAt(entries: ChatMessage[], checkpoint: ChatMessage) {
    const at = entries.findIndex((entry) => entry.uid === checkpoint.uid)
    if (at <= 0) return false
    // Nothing but the command's own entry separates them: both are saved in one go.
    for (let i = at - 1; i >= 0; i -= 1) {
        const command = entries[i].content.Command
        if (command !== undefined) return command === 'lobotomy'
        if (entries[i].content.Checkpoint !== undefined) break
    }
    return false
}

/**
 * A turn's column. Its work is part of what the agent says, so a line of work sits closer to the
 * words on either side of it than two paragraphs do; cards, questions and the person keep their room.
 */
const TURN = 'flex flex-col gap-20 [&>[data-said]+[data-work]]:-mt-12 [&>[data-work]+[data-said]]:-mt-12 [&>[data-work]+[data-work]]:-mt-12'

/** Whether a turn has more than one part, so each trail shows its own time and the reply the whole. */
function ReplyStats({ footer }: { footer: ReplyFooter }) {
    const note = [
        footer.model,
        footer.duration && `Took ${footer.duration}.`,
        footer.estimated ? 'Estimated from list prices.' : 'No price is known for this model.',
    ].filter(Boolean)
    return (
        <>
            {footer.model && (
                <>
                    <span className="truncate">{footer.model}</span>
                    <span aria-hidden>·</span>
                </>
            )}
            <ReplyCost label={footer.label} sections={footer.sections} total={footer.total} note={note.join(' · ')} />
            {footer.duration && (
                <>
                    <span aria-hidden>·</span>
                    <span className="flex-none">{footer.duration}</span>
                </>
            )}
        </>
    )
}

function inParts(turn: Turn) {
    return turn.blocks.length > 1
}

/** The app whose page sent this message for the person, as the message itself says. */
const sentByPage = (content: object) =>
    'client_event' in content ? (content as { client_event: { data?: { app?: { id?: string } } } }).client_event.data?.app?.id : undefined

/** The emoji agents put on a person's message, each with who did. */
const reactedBy = (reactions: ChatMessage['reactions']) => {
    const by = new Map<string, string[]>()
    for (const r of reactions ?? []) {
        if (r.kind === 'agent') by.set(r.emoji, [...(by.get(r.emoji) ?? []), r.user_name ?? r.user_id])
    }
    return [...by]
}

/** Nothing came before the message read mid-turn but a reaction: the name line follows it instead. */
const startsWithMessage = (turn: Turn) => turn.blocks[0]?.kind === 'steer'

export function MessageList({ loading, liveReplies, liveSpeaking, state, agent, topicId, greeting, greetingMeta, greetingAction, hasOlder, bottomInset = 0, topInset = 0, insetRight = 0, compact, onScrollbarWidth, onScrolled, meltAt, loadingOlder, onLoadOlder, onReact, onSendNow, error, clientCalls, trailCalls, questions, pages, byPlatformName, prompts, onLoadThrough, jump: wanted, onJumped: onArrived }: Props) {
    const { entries } = state
    const me = useSession((s) => s.user)
    const refer = useContext(ReferringContext)?.refer
    // The apps' names, for the mark on a message an app's page sent.
    const apps = useApps((s) => s.apps)
    const turns = useMemo(() => orderTurnsBySent(groupHistory(entries)), [entries])
    const statsForNames = useMemo(() => {
        const list: VizierResponseStats[] = []
        for (const entry of entries) {
            const content = entry.content.Response?.content
            const stats = content ? replyStats(content) : undefined
            if (stats) list.push(stats)
        }
        return list
    }, [entries])
    const statsNames = useStatsNames(statsForNames)
    // What the agent saved while it worked, under the stretch of work that saved it.
    const saved = useMemo(() => filesByTrail(turns, state.files), [turns, state.files])
    const prices = usePrices()

    // Entity wiki links on the page: the store's index answers what it can, one
    // batched resolve settles the rest, and a target that is gone draws broken instead of
    // navigating nowhere. Unresolved renders optimistically live.
    const linkTargetsLoaded = useLinkTargets((s) => s.loaded[agent.id])
    const refreshLinkTargets = useLinkTargets((s) => s.refresh)
    const resolveLinks = useLinkTargets((s) => s.resolve)
    const pageLinks = useMemo(() => {
        const texts: string[] = []
        for (const e of entries) {
            const c = e.content
            if (c.Request) texts.push(requestText(c.Request.content))
            else if (c.Response) {
                const t = replyText(c.Response.content)
                if (t) texts.push(t)
            } else if (typeof c.AssistantMessage === 'string') texts.push(c.AssistantMessage)
        }
        return texts.flatMap(collectEntityLinks)
    }, [entries])
    const [broken, setBroken] = useState<ReadonlySet<string>>(NO_BROKEN)
    useEffect(() => {
        if (!linkTargetsLoaded) {
            void refreshLinkTargets(agent.id)
            return
        }
        if (pageLinks.length === 0) {
            setBroken(NO_BROKEN)
            return
        }
        let alive = true
        void resolveLinks(agent.id, pageLinks).then((map) => {
            if (!alive) return
            const next = new Set(Object.entries(map).filter(([, ok]) => !ok).map(([key]) => key))
            setBroken(next.size > 0 ? next : NO_BROKEN)
        })
        return () => {
            alive = false
        }
    }, [agent.id, linkTargetsLoaded, pageLinks, refreshLinkTargets, resolveLinks])
    const scroller = useRef<HTMLDivElement>(null)
    // The scroller as state too, so the scroll-bar measurement starts when the element attaches,
    // not only on mount (the ref can still be empty then, which left the composer misaligned).
    const [scrollEl, setScrollEl] = useState<HTMLDivElement | null>(null)
    const attachScroller = useCallback((el: HTMLDivElement | null) => {
        scroller.current = el
        setScrollEl(el)
    }, [])
    useEffect(() => {
        const el = scrollEl
        if (!el || !onScrollbarWidth) return
        const measure = () => onScrollbarWidth(el.offsetWidth - el.clientWidth)
        measure()
        // The bar comes and goes with the content's height, not only the box's size.
        const ro = new ResizeObserver(measure)
        ro.observe(el)
        if (el.firstElementChild) ro.observe(el.firstElementChild)
        return () => ro.disconnect()
    }, [scrollEl, onScrollbarWidth])
    const [melting, setMelting] = useState(false)
    useEffect(() => {
        const scrolled = (scrollEl?.scrollTop ?? 0) > 0
        setMelting(scrolled)
        onScrolled?.(scrolled)
    }, [scrollEl, onScrolled])
    const [pinned, setPinned] = useState(true)
    const [unseen, setUnseen] = useState(0)
    // Where a quote was said, marked for a moment. One further back than what is loaded has no
    // time to load back to, so the older pages are walked, as for a search result.
    const [shownFrom, setShownFrom] = useState<string | null>(null)
    function showEntry(uid: string) {
        setShownFrom(uid)
    }
    const target = useMemo(() => wanted ?? (shownFrom ? { uid: shownFrom } : undefined), [wanted, shownFrom])

    // A conversation opens with its newest items, so the click answers at once; the older ones
    // follow in a transition, which gives way to input. A jump may need any of them, so it waits
    // for none.
    const conversation = `${agent.id}/${topicId ?? ''}`
    const [drawnFor, setDrawnFor] = useState<string | null>(null)
    const whole = drawnFor === conversation || !!target
    // The conversation last on screen in full.
    const wholeOnScreen = useRef<string | null>(null)
    // How far from the end the person scrolled, and in which conversation.
    const fromEnd = useRef<{ conversation: string; px: number } | null>(null)
    // A conversation opens at its end, wherever the one before it was left.
    useLayoutEffect(() => setPinned(true), [conversation])
    const any = entries.length > 0
    useLayoutEffect(() => {
        if (!any) return
        if (!whole) {
            startTransition(() => setDrawnFor(conversation))
            return
        }
        // Drawn in full for a jump: it stays so once the jump is made.
        setDrawnFor(conversation)
        if (wholeOnScreen.current === conversation) return
        wholeOnScreen.current = conversation
        // The older items came in above: what was being read stays where it was.
        const el = scroller.current
        if (!el) return
        if (pinned) el.scrollTop = el.scrollHeight
        else if (fromEnd.current?.conversation === conversation) el.scrollTop = el.scrollHeight - fromEnd.current.px
    }, [any, whole, conversation]) // eslint-disable-line react-hooks/exhaustive-deps
    const lastCount = useRef(entries.length)
    // The turns drawn while they ran: when one finishes, it settles in place instead of arriving.
    const seenLive = useRef(new Set<string>())
    // The entries already drawn, as of the last render that reached the screen.
    const shown = useRef(new Set<string>())
    useEffect(() => {
        shown.current = new Set(entries.map((e) => e.uid))
    }, [entries])

    // Stay at the bottom while it grows, unless the person scrolled up.
    useEffect(() => {
        const el = scroller.current
        if (!el) return
        if (pinned) {
            el.scrollTop = el.scrollHeight
            setUnseen(0)
        } else if (entries.length > lastCount.current) {
            setUnseen((n) => n + (entries.length - lastCount.current))
        }
        lastCount.current = entries.length
    }, [entries, state.phase, state.queued.length, pinned, topInset])
    // The composer can grow after the list scrolled (its pills arrive with their data): stay at
    // the end through the spacer's own transition.
    const spacer = useRef<HTMLDivElement>(null)
    useEffect(() => {
        const el = scroller.current
        if (!el || !spacer.current || !pinned) return
        const ro = new ResizeObserver(() => {
            el.scrollTop = el.scrollHeight
        })
        ro.observe(spacer.current)
        return () => ro.disconnect()
    }, [scrollEl, pinned])

    const byAnchor = new Map<string, Turn>()
    let open: Turn | undefined
    for (const t of turns) {
        if (t.anchorUid) byAnchor.set(t.anchorUid, t)
        else if (!t.outcome && !t.aborted) open = t
    }
    const running = state.phase !== 'idle'
    // The deliveries that started a turn of their own, while the agent was idle.
    const wakers = new Set(turns.flatMap((t) => (t.request ? [t.request.uid] : [])))
    // Messages a running turn read mid-turn: drawn inside that turn, between its parts.
    const steered = new Set(turns.flatMap((t) => t.blocks.flatMap((b) => (b.kind === 'steer' ? [b.id] : []))))

    const sentBy = (appId: string | undefined) => {
        if (!appId) return undefined
        const app = apps.find((a) => a.id === appId)
        return { name: app?.name ?? 'an app', icon: app?.icon, picture: app?.picture }
    }

    // A person's message, in the conversation or between the parts of the turn that read it.
    const personMessage = (e: ChatMessage) => {
        const request = e.content.Request!
        const content = request.content
        const attachments = requestAttachments(content, request.attachments)
        const spoken = requestSpoken(content)
        const text = requestText(content)
        const about = referencesOf(request.metadata)
        const from = byPlatformName && request.user ? shownSender(request) : undefined
        const marks = reactedBy(e.reactions)
        // A web conversation is its own person's: an older message in it names no account.
        const account = request.sender?.user_id ?? (byPlatformName ? undefined : me?.user_id)
        return (
            <PersonMessage
                account={account}
                own={account !== undefined && account === me?.user_id}
                data-prompt-uid={e.uid}
                data-history-uid={e.uid}
                className="scroll-mt-24"
                name={from?.name}
                username={from?.seed ?? (request.user || me?.username)}
                sender={from?.sender}
                time={time(request.timestamp)}
                from={sentBy(request.app_origin?.app_id ?? sentByPage(content))}
                reactions={
                    marks.length
                        ? marks.map(([emoji, who]) => (
                              <Pop key={emoji}>
                                  <ReactionMark emoji={emoji} who={who.join(', ')} />
                              </Pop>
                          ))
                        : undefined
                }
                references={about.length ? <SentReferences references={about} files={state.files} onShow={showEntry} /> : undefined}
                attachments={
                    attachments.length ? (
                        <ReplyMedia
                            mine
                            attachments={attachments}
                            spoken={spoken}
                            openTranscript
                            // A drawn voice message with no text yet is still being recognised.
                            transcribing={!!spoken && !spoken.transcript && e.uid.startsWith('live-')}
                        />
                    ) : undefined
                }
            >
                {/* A voice message's words are its player's transcript. */}
                {!spoken && text !== '' && (
                    <Markdown size="document" slashWords>
                        {rewriteEntityLinks(agent.id, text)}
                    </Markdown>
                )}
            </PersonMessage>
        )
    }

    // The words as they read, not their markdown.
    const replyTo = (text: string, uid: string | undefined) => {
        const drawn = uid && scroller.current?.querySelector<HTMLElement>(`[data-quotable="${CSS.escape(uid)}"]`)
        const reference = quote((drawn && prose(drawn)) || text, uid)
        if (reference) refer?.(reference)
    }

    // The agent's name line, once at the top of a turn (and again where it carries on after a
    // message the person sent mid-turn).
    const head = (at?: string, working?: boolean, note?: string) => <AgentHeader agentId={agent.id} name={agent.name} live={agent.live} working={working} image={agent.image} time={time(at)} note={note} />

    // Replies that came as text. Turning spoken replies on afterwards must not turn one of them into
    // a player waiting for a recording that never comes.
    const written = useRef(new Set<string>())

    const reply = (turn: Turn) => {
        const outcome = turn.outcome
        const content = outcome?.content.Response?.content
        const text = content ? replyText(content) : null
        const attachments = replyAttachments(content, outcome?.content.Response?.attachments)
        const spoken = replySpoken(content)
        // A live voice reply whose recording is not kept yet: the same card from the start, waiting
        // for its player, instead of text that turns into a card when the speaking ends.
        const said = turn.request?.content.Request
        if (!liveReplies && outcome) written.current.add(outcome.uid)
        const waitingForAudio =
            !!liveReplies &&
            !!outcome &&
            !written.current.has(outcome.uid) &&
            !spoken &&
            !!text &&
            turns[turns.length - 1]?.key === turn.key &&
            !!said &&
            (said.spoken === true || 'audio_chat' in said.content)
        const stats = content ? replyStats(content) : undefined
        if (stats?.provider && stats.model) prices.load(stats.provider, stats.model)
        for (const extra of stats?.also_used ?? []) prices.load(extra.provider, extra.model)
        const price = stats?.provider && stats.model ? prices.prices[`${stats.provider}/${stats.model}`] : undefined
        const names = stats ? statsNames[statsNameKey(stats)] : undefined
        const fact = routeFact(stats, names?.actual)
        return (
            <div key={`reply-${turn.key}`} data-history-uid={outcome?.uid} className="flex flex-col gap-8">
                {(text != null || attachments.length > 0) && (
                    <AgentReply
                        stats={stats ? <ReplyStats footer={replyFooter(stats, price, inParts(turn) ? outcomeDurationMs(outcome) : undefined, prices.prices, names)} /> : undefined}
                        route={fact}
                        onReply={refer && text ? () => replyTo(text, outcome?.uid) : undefined}
                        onCopy={text != null ? () => void navigator.clipboard?.writeText(text) : undefined}
                        reactions={
                            outcome && (
                                <Reactions
                                    reactions={outcome.reactions ?? []}
                                    disabled={outcome.serverUid === false}
                                    onToggle={(emoji, action) => onReact(outcome.uid, emoji, action)}
                                />
                            )
                        }
                    >
                        <div className="flex flex-col gap-16">
                            {/* A spoken reply's transcript is open in its player, read along as it is heard. */}
                            {text != null && text !== '' && !spoken && !waitingForAudio && (
                                <div data-quotable={outcome?.uid}>
                                    <Markdown>{rewriteEntityLinks(agent.id, text)}</Markdown>
                                </div>
                            )}
                            {waitingForAudio && text && <PendingAudio transcript={text} speaking={liveSpeaking} />}
                            {/* A written reply's prose is the reply, not what an audio beside it says. */}
                            <ReplyMedia attachments={attachments} spoken={spoken} openTranscript={!!spoken} />
                        </div>
                    </AgentReply>
                )}
            </div>
        )
    }

    // A turn's parts in the order they happened: each stretch of work folded into the flow, and
    // what the agent said on the way at the size of its reply. `live`: the last part is still open.
    const parts = (turn: Turn, live: boolean) => {
        const lastTrail = lastBlockOf(turn, 'trail')
        const failed = !!(turn.outcome && replyError(turn.outcome.content.Response!.content))
        const under = trailCalls?.(turns, turn, live)
        const drawn = turn.blocks.map((block, i) => {
            if (block.kind === 'message')
                return (
                    // Said on the way: no footer of its own, but it can be copied, from a button that
                    // shows on hover or focus in a gutter the text leaves free.
                    <div key={block.id} data-said data-history-uid={block.id} className="group relative pr-32">
                        <div data-quotable={block.id}>
                            <Markdown>{rewriteEntityLinks(agent.id, block.text)}</Markdown>
                        </div>
                        {/* Placed by its wrapper: the button sets its own position, relative, for its badge. */}
                        <span className="absolute top-0 right-0 opacity-0 transition-opacity group-hover:opacity-100 group-focus-within:opacity-100">
                            <IconButton
                                variant="ghost"
                                size="sm"
                                icon="copy"
                                aria-label="Copy message"
                                onClick={() => void navigator.clipboard?.writeText(block.text)}
                            />
                        </span>
                    </div>
                )
            if (block.kind === 'steer') {
                // The person's message read mid-turn, between the work before it and the work after.
                // The agent carries on after it: its name line starts the next part, as it starts the
                // turn, only after the last of messages read together. Its time is when the agent read it.
                const resumes = turn.blocks[i + 1]?.kind !== 'steer'
                return (
                    <div key={block.id} className="flex flex-col gap-20">
                        {personMessage(block.entry)}
                        {resumes && (live || i < turn.blocks.length - 1 || !onlyReacted(turn)) && head(block.entry.timestamp)}
                    </div>
                )
            }
            const open = live && i === turn.blocks.length - 1
            const below = under?.get(i)
            const made = saved.get(trailKey(block.events) ?? '')
            const drawing = open ? drawingIn(block.events, made) : 0
            return (
                // Kept when it stops being the open one, so a trail opened while it ran stays open.
                <div key={block.events[0]?.id ?? i} data-work={below ? undefined : true} className="flex flex-col gap-8">
                <Trail
                    trail={block.events}
                    live={open}
                    turnRunning={live}
                    durationMs={inParts(turn) ? blockDurationMs(block) : (outcomeDurationMs(turn.outcome) ?? blockDurationMs(block))}
                    failed={i === lastTrail && failed}
                    aborted={i === lastTrail && turn.aborted}
                    agentName={agent.name}
                    agentId={agent.id}
                    waiting={i === lastTrail && isWaiting(turn.clientCalls.filter((c) => c.category === 'browser'))}
                />
                {(made || drawing > 0) && <FileStrip files={(made ?? []).map(savedFile)} drawing={drawing} agentId={agent.id} />}
                {below}
                </div>
            )
        })
        // Calls no stretch of work claims go after the work.
        return [...drawn, ...(under?.get(-1) ?? [])]
    }

    // One turn: its parts (work, and what the agent said on the way), then what it said at the end.
    // `settle`: the turn was on screen while it ran, so only its reply is new and arrives.
    const block = (turn: Turn, key: string | undefined, settle = false) => {
        // Everything above the reply.
        const body = [...parts(turn, false), clientCalls?.(turn, false), pages?.(turn), questions?.(turn)].filter(Boolean)
        const silent = onlyReacted(turn)
        return (
        <div key={key} className="flex flex-col gap-10">
            {!startsWithMessage(turn) && head(turn.outcome?.timestamp, false, turn.outcome?.content.Response?.resumed ? 'resumed after a restart' : undefined)}
            {/* A question card is part of what the agent said, so the reply's reactions and model line
                close the turn below it. */}
            <div className={TURN}>
                {body}
                {turn.outcome && !silent && <div data-said>{settle ? <Focus>{reply(turn)}</Focus> : reply(turn)}</div>}
            </div>
        </div>
        )
    }

    const items: ReactNode[] = []
    // A turn's identity on screen, kept across its end: its first step, which arrives already
    // stored. Its request is a stand-in until the history is read back, and changes id then.
    const turnId = (turn: Turn) => {
        const first = turn.blocks[0]
        if (!first) return turn.key
        return first.kind === 'trail' ? (first.events[0]?.id ?? turn.key) : first.id
    }
    // What just arrived comes into focus. History that loads as a batch (the page opening, an older
    // page) was already there, so it is simply drawn.
    const fresh = entries.filter((e) => !shown.current.has(e.uid)).length
    // So was what is drawn late because the conversation opened with its newest items.
    const batch = fresh > 3 || (whole && wholeOnScreen.current !== conversation)
    // Before the first thing drawn of a later day. A chat that only holds today says nothing.
    let day = ''
    let moment = ''
    const newDay = () => {
        const next = moment && dayOf(moment)
        if (next <= day) return
        const title = dayTitle(moment)
        if (day || title !== 'Today') items.push(<DayDivider key={`day-${next}`}>{title}</DayDivider>)
        day = next
    }
    const arrive = (node: ReactNode, key: string) => {
        newDay()
        items.push(
            <Focus key={key} instant={batch}>
                {node}
            </Focus>
        )
    }
    // The person's own words: from the message box to here, when they were just sent.
    const send = (node: ReactNode, key: string, text: string) => {
        newDay()
        items.push(
            <Sent key={key} text={text} instant={batch}>
                {node}
            </Sent>
        )
    }
    // A message keeps its place on screen when the stored one takes over from the one drawn as it
    // was sent: both carry the time this page gave it.
    const keys = new Set<string>()
    const sentKey = (e: ChatMessage) => {
        const { client_timestamp, timestamp } = e.content.Request!
        const at = client_timestamp ?? (isLive(e) ? timestamp : undefined)
        const key = at && !keys.has(at) ? at : e.uid
        keys.add(key)
        return `sent-${key}`
    }
    for (const e of entries) {
        const c = e.content
        const turn = byAnchor.get(e.uid)
        // An answer finished past midnight still belongs under its question.
        moment = turn?.request?.timestamp ?? e.timestamp ?? ''
        if (c.Request) {
            const content = c.Request.content
            if ('woken' in content || 'app_scheduled' in content) {
                // The agent started this turn in this conversation itself, or an
                // app's schedule did. It is not the person's message, so it is drawn
                // as a closed divider above the trail of what it did: the instruction is long
                // and was not written for the person, so they open it if they want it.
                arrive(
                    <WorkEntry
                        key={e.uid}
                        agentId={agent.id}
                        label={'woken' in content ? 'Worked on this' : `Scheduled: ${content.app_scheduled.schedule}`}
                        meta={time(e.timestamp)}
                        instruction={requestText(content)}
                    />,
                    e.uid
                )
                continue
            }
            if ('unattended' in content) continue
            if (isDetachedDelivery(content)) {
                // Delivered mid-turn, it is a step of that turn's trail (`groupHistory`); only a
                // delivery that woke an idle agent is drawn here, as the line its turn answers.
                if (!wakers.has(e.uid)) continue
                // One delivery may carry finished scripts and worker updates.
                const parts = splitDelivery(content.detached_delivery)
                arrive(
                    <Arrivals key={e.uid} scripts={parseDelivery(parts.scripts)} workers={parts.workers} />,
                    e.uid
                )
                continue
            }
            if (isBackgroundReport(content)) {
                const r = content.background_report
                const found = r.entries ?? []
                arrive(
                    <DeliveryLine key={e.uid} subject="Background work" words="reported" time={`${found.length} piece${found.length === 1 ? '' : 's'}`}>
                        {found.map((en, i) => (
                            <TrailItem key={i} className="flex flex-col gap-4">
                                <p className="type-small text-faint">
                                    {i + 1}. {en.prompt} · {en.state}
                                </p>
                                <Markdown size="document" entities={agent.id}>{en.text || '_No answer._'}</Markdown>
                            </TrailItem>
                        ))}
                    </DeliveryLine>,
                    e.uid
                )
                continue
            }
            // Read mid-turn: it is drawn inside the turn that read it, between that turn's parts.
            if (steered.has(e.uid)) continue
            send(personMessage(e), sentKey(e), requestText(content))
            continue
        }
        if (turn && (c.Response || c.Checkpoint !== undefined || c.Command !== undefined)) {
            // The finished turn settles in as one piece: the work it did and
            // what it said arrive together.
            if ((c.Response && !onlyReacted(turn)) || turn.blocks.length || turn.clientCalls.length || turn.questions.length || turn.pages.length) {
                // Seen while it ran: the same element as the live turn, so what was already on
                // screen stays put rather than arriving again.
                if (seenLive.current.has(turnId(turn))) {
                    newDay()
                    items.push(<div key={`turn-${turnId(turn)}`}>{block(turn, undefined, true)}</div>)
                } else arrive(block(turn, `turn-${e.uid}`), `turn-${e.uid}`)
            }
            // A trail already says it stopped; a turn stopped before any step gets the same line.
            if (c.Command === 'abort' && turn.aborted && !turn.blocks.some((b) => b.kind === 'trail'))
                arrive(
                    <ActivityTrail key={`stop-${e.uid}`} state="done" agentName={<AgentName agentId={agent.id}>{agent.name}</AgentName>} title="stopped" counts={stopTime(e)} />,
                    `stop-${e.uid}`
                )
        }
        if (c.Checkpoint !== undefined) {
            const handover = typeof c.Checkpoint === 'string' ? c.Checkpoint : c.Checkpoint?.handover
            // `/lobotomy` asks for exactly this: a checkpoint that carries nothing over. The
            // divider says which of the two it was, because they read the same without it.
            const kind = lobotomyAt(entries, e) ? 'lobotomy' : 'checkpoint'
            arrive(<CheckpointEntry key={`cp-${e.uid}`} handover={handover ?? null} kind={kind} agentId={agent.id} />, `cp-${e.uid}`)
        }
        // A command the person ran: `/checkpoint` and `/lobotomy` are drawn as the message they
        // typed, since the divider alone does not say one was asked for. An abort already
        // has the line that says the agent stopped.
        if (c.Command && c.Command !== 'abort' && isCommand(c.Command)) {
            arrive(
                <PersonMessage key={`cmd-${e.uid}`} account={me?.user_id} own username={me?.username} time={time(e.timestamp)}>
                    <Markdown size="document" slashWords>{`/${c.Command}`}</Markdown>
                </PersonMessage>,
                `cmd-${e.uid}`
            )
        }
    }

    moment = ''
    if (open && (running || open.blocks.length || open.clientCalls.length || open.questions.length || open.pages.length)) {
        seenLive.current.add(turnId(open))
        items.push(
            // The same shape as a finished turn's block, so it settles in place when it ends.
            <div key={`turn-${turnId(open)}`}>
                <div className="flex flex-col gap-10">
                    {!startsWithMessage(open) && head(undefined, running)}
                    <div className={TURN}>
                        {parts(open, running)}
                        {/* Between rounds there is no open trail yet, but the agent is still working. */}
                        {running && open.blocks[open.blocks.length - 1]?.kind !== 'trail' && (
                            <div data-work>
                                <Trail trail={[]} live agentName={agent.name} agentId={agent.id} />
                            </div>
                        )}
                        {clientCalls?.(open, true)}
                        {pages?.(open)}
                        {questions?.(open)}
                    </div>
                </div>
            </div>
        )
    } else if (running) {
        items.push(
            <div key="live-empty" className="flex flex-col gap-10">
                {head(undefined, true)}
                <Trail trail={[]} live agentName={agent.name} agentId={agent.id} />
            </div>
        )
    }

    state.queued.forEach((q) =>
        send(
            <PersonMessage
                account={me?.user_id}
                own
                key={`q-${q.id}`}
                data-prompt-uid={waitingUid(q.id)}
                className="scroll-mt-24"
                queued={{ sending: q.sending, failed: q.nowFailed, onSendNow: onSendNow && canSendNow(q) ? () => onSendNow(q.sentAt) : undefined }}
                username={me?.username}
                references={q.references?.length ? <SentReferences references={q.references} files={state.files} onShow={showEntry} /> : undefined}
                attachments={
                    q.recording ? (
                        <ReplyMedia
                            mine
                            attachments={[q.recording]}
                            spoken={{ attachment: q.recording, transcript: q.text || null }}
                            openTranscript
                            transcribing={!q.text}
                        />
                    ) : q.attachments?.length ? (
                        <ReplyMedia mine attachments={q.attachments} />
                    ) : undefined
                }
            >
                {/* A voice message's words are its player's transcript. */}
                {!q.recording && q.text !== '' && <Markdown size="document" slashWords>{q.text}</Markdown>}
            </PersonMessage>,
            `q-${q.id}`,
            q.text
        )
    )
    if (error) arrive(<div key="error">{error}</div>, 'error')

    const source = useMemo(() => (topicId ? { agentId: agent.id, topicId } : null), [agent.id, topicId])

    // The prompt ruler (right edge, from tablet width up): the whole conversation as a few marks,
    // with a card for the prompt they are rolled to. Jumps scroll to a prompt, loading the history back to it when needed.
    const index = useMemo(() => withWaiting(promptIndex(prompts ?? [], entries), state.queued), [prompts, entries, state.queued])
    const showRuler = index.length > 0
    // Unmeasured, the newest prompt: a conversation opens at its end.
    const [measured, setCurrent] = useState<number | null>(null)
    const current = measured ?? Math.max(0, index.length - 1)
    const tops = useRef(new Map<string, number>())
    const held = useRef<string | null>(null)
    const release = useCallback(() => {
        held.current = null
    }, [])
    const measure = useCallback(() => {
        const el = scroller.current
        if (!el) return
        // The reading line: a third of the way down. At either end of the conversation it is that
        // edge of the view: at the top the first prompt on screen is the one being read, at the
        // bottom the newest.
        const box = el.getBoundingClientRect()
        const atStart = el.scrollTop < 4
        const atEnd = !atStart && el.scrollHeight - el.scrollTop - el.clientHeight < 4
        const line = box.top + (atStart ? topInset + 32 : atEnd ? el.clientHeight - 48 : el.clientHeight / 3)
        const next = new Map<string, number>()
        el.querySelectorAll<HTMLElement>('[data-prompt-uid]').forEach((n) => {
            if (n.dataset.promptUid) next.set(n.dataset.promptUid, n.getBoundingClientRect().top - line)
        })
        tops.current = next
        // A prompt jumped to stays the one being read until the person scrolls themself: where
        // the page cannot scroll it to the reading line, a neighbour would otherwise take over.
        const kept = held.current ? index.findIndex((m) => m.uid === held.current) : -1
        setCurrent(kept >= 0 ? kept : currentPrompt(index, next))
    }, [index, topInset])
    const frame = useRef(0)
    const measureSoon = useCallback(() => {
        cancelAnimationFrame(frame.current)
        frame.current = requestAnimationFrame(measure)
    }, [measure])
    useEffect(() => {
        measureSoon()
        return () => cancelAnimationFrame(frame.current)
    }, [measureSoon, entries, whole])

    const pendingJump = useRef<string | null>(null)
    const scrollToPrompt = useCallback((uid: string) => {
        const node = scroller.current?.querySelector<HTMLElement>(`[data-prompt-uid="${CSS.escape(uid)}"]`)
        if (!node) return false
        const reduced = window.matchMedia?.('(prefers-reduced-motion: reduce)').matches
        // A long way is jumped, not scrolled: a smooth scroll over many screens takes seconds.
        const view = scroller.current
        const far = view ? Math.abs(node.getBoundingClientRect().top - view.getBoundingClientRect().top) > view.clientHeight * 3 : false
        node.scrollIntoView({ block: 'start', behavior: reduced || far ? 'auto' : 'smooth' })
        return true
    }, [])
    const jump = useCallback(
        (i: number) => {
            const mark = index[i]
            if (!mark) return
            held.current = mark.uid
            setCurrent(i)
            if (scrollToPrompt(mark.uid)) return
            pendingJump.current = mark.uid
            void onLoadThrough?.(mark)
        },
        [index, onLoadThrough, scrollToPrompt]
    )
    // A jump that had to load older history lands once the prompt is on the page.
    useEffect(() => {
        if (pendingJump.current && scrollToPrompt(pendingJump.current)) pendingJump.current = null
    }, [entries, whole, scrollToPrompt])

    // Opening at one entry, from a search result or a quote: load back to it, put it on the reading line and
    // mark it for a moment.
    const onJumped = useCallback(() => {
        setShownFrom(null)
        onArrived?.()
    }, [onArrived])
    const loadedTo = useRef<string | null>(null)
    useEffect(() => {
        if (!target) return
        const at = entries.findIndex((e) => e.uid === target.uid)
        if (at < 0) {
            if (loadingOlder) return
            // With its time, one request reaches it; without, older pages are walked back.
            if (target.time && onLoadThrough) {
                if (loadedTo.current !== target.uid) {
                    loadedTo.current = target.uid
                    void onLoadThrough({ uid: target.uid, timestamp: target.time })
                    return
                }
            } else if (hasOlder) {
                onLoadOlder()
                return
            }
            // It is gone: the chat stays at its end.
            onJumped()
            return
        }
        // Let go of the end first, or the list scrolls straight back to it.
        if (pinned) {
            setPinned(false)
            return
        }
        const view = scroller.current
        if (!view) return
        // An entry that draws nothing of its own (a reply said twice) is shown by the next one.
        let node: HTMLElement | null = null
        for (let i = at; i < entries.length && !node; i += 1) {
            node = view.querySelector<HTMLElement>(`[data-history-uid="${CSS.escape(entries[i].uid)}"]`)
        }
        if (node) {
            view.scrollTop += node.getBoundingClientRect().top - view.getBoundingClientRect().top - view.clientHeight / 3
            const found = node
            found.setAttribute('data-found', '')
            window.setTimeout(() => found.removeAttribute('data-found'), 1600)
        }
        onJumped()
    }, [target, entries, pinned, hasOlder, loadingOlder, onLoadOlder, onLoadThrough, onJumped])

    useAction(
        'previous-prompt',
        showRuler && {
            run: () => {
                // From inside a long reply, first the top of the prompt it answers.
                const top = tops.current.get(index[current]?.uid ?? '')
                jump(top !== undefined && top < -8 ? current : current - 1)
            },
        }
    )
    useAction('next-prompt', showRuler && { run: () => jump(current + 1) })

    const describe = useCallback(
        (i: number) => {
            const mark = index[i]
            return mark ? { text: mark.preview, reply: mark.reply ?? undefined, time: mark.timestamp ? markTime(mark.timestamp) : undefined } : undefined
        },
        [index]
    )

    const cut = !whole && items.length > FIRST_DRAWN

    return (
        <EntityBroken.Provider value={broken}>
        <DetachedSource.Provider value={source}>
        <div className="relative flex min-h-0 flex-1 flex-col">
            <div
                ref={attachScroller}
                className={`flex min-h-0 flex-1 flex-col overflow-y-auto [--list-pad:24px] ${meltAt ? 'melt-under' : ''} ${compact ? 'md:[--list-pad:16px]' : showRuler ? 'md:[--list-pad:56px]' : ''}`}
                data-melting={melting || undefined}
                style={{ '--melt-at': `${meltAt ?? 0}px`, paddingTop: topInset + 24, scrollPaddingTop: topInset + (meltAt ? 20 : 0), paddingLeft: 'var(--list-pad)', paddingRight: `calc(var(--list-pad) + ${insetRight}px)` } as CSSProperties}
                // The person scrolling themself lets go of a prompt jumped to.
                onWheel={release}
                onTouchStart={release}
                onPointerDown={release}
                onKeyDown={release}
                onScroll={(e) => {
                    const el = e.currentTarget
                    fromEnd.current = { conversation, px: el.scrollHeight - el.scrollTop }
                    setMelting(el.scrollTop > 0)
                    onScrolled?.(el.scrollTop > 0)
                    setPinned(el.scrollHeight - el.scrollTop - el.clientHeight < 48)
                    measureSoon()
                }}
            >
                {/* max-w-3xl: the messages sit well inside the composer. */}
                <div className="mx-auto flex w-full max-w-3xl flex-1 flex-col gap-20">
                    {/* Not over a cut list: in view there, it would load a page nobody scrolled to. */}
                    {hasOlder && !cut && <LoadMore look="auto" label="Load older" loading={loadingOlder} onLoad={onLoadOlder} />}
                    {items.length === 0 && !running && loading ? (
                        <HistorySkeleton />
                    ) : items.length === 0 && !running ? (
                        <div className="my-auto flex w-full flex-col items-center gap-20">
                            <ChatGreeting agentId={agent.id} name={agent.name} live={agent.live} image={agent.image} greeting={greeting} meta={greetingMeta ?? 'Nothing sent yet'} />
                            {greetingAction}
                        </div>
                    ) : cut ? (
                        items.slice(-FIRST_DRAWN)
                    ) : (
                        items
                    )}
                </div>
                {/* Room for the composer floating over the list. A spacer, not padding-bottom: WebKit
                    leaves a flex scroll container's end padding out of what can be scrolled to. */}
                <div ref={spacer} aria-hidden className="shrink-0 transition-[height] duration-[var(--vz-duration-slow)]" style={{ height: bottomInset + 16 }} />
            </div>
            {showRuler && !compact && (
                <div className="pointer-events-none absolute left-0 hidden md:block" style={{ top: topInset, bottom: bottomInset, right: insetRight }}>
                    <PromptRuler agentId={agent.id} agentName={agent.name} agentImage={agent.image} total={index.length} current={current} preview={describe} onJump={jump} />
                </div>
            )}
            {refer && <QuoteSelection scroller={scroller} topInset={topInset} onQuote={refer} />}
            <Presence>
                {!pinned && (
                    <motion.div
                        key="jump"
                        className="absolute inset-x-0 flex justify-center"
                        style={{ bottom: bottomInset + 8 }}
                        initial={{ opacity: 0, y: 8 }}
                        animate={{ opacity: 1, y: 0 }}
                        exit={{ opacity: 0, y: 8 }}
                    >
                        <JumpToLatest
                            count={unseen}
                            onClick={() => {
                                const el = scroller.current
                                if (el) el.scrollTo({ top: el.scrollHeight, behavior: 'smooth' })
                                setPinned(true)
                            }}
                        />
                    </motion.div>
                )}
            </Presence>
        </div>
        </DetachedSource.Provider>
        </EntityBroken.Provider>
    )
}

// A read that comes back at once should not flash a placeholder.
function HistorySkeleton() {
    const [due, setDue] = useState(false)
    useEffect(() => {
        const t = setTimeout(() => setDue(true), SKELETON_AFTER)
        return () => clearTimeout(t)
    }, [])
    return due ? <Skeleton variant="chat" className="mt-auto" /> : null
}

function WorkEntry({ agentId, label, meta, instruction }: { agentId: string; label: string; meta: string; instruction: string }) {
    const [open, setOpen] = useState(false)
    return (
        <div className="flex flex-col gap-8">
            <WorkDivider agentId={agentId} label={label} meta={meta} open={open} onClick={() => setOpen((o) => !o)} />
            <Presence>
                {open && (
                    <motion.div
                        key="instruction"
                        initial={{ height: 0, opacity: 0 }}
                        animate={{ height: 'auto', opacity: 1 }}
                        exit={{ height: 0, opacity: 0 }}
                        className="overflow-hidden"
                    >
                        <HandoverSummary heading="Instruction">
                            <Markdown entities={agentId}>{instruction}</Markdown>
                        </HandoverSummary>
                    </motion.div>
                )}
            </Presence>
        </div>
    )
}

function CheckpointEntry({ handover, kind, agentId }: { handover: string | null; kind: 'checkpoint' | 'lobotomy'; agentId: string }) {
    const [open, setOpen] = useState(false)
    return (
        <div className="flex flex-col gap-8">
            <CheckpointDivider kind={kind} detail={handover ? 'handed over' : undefined} open={open} onClick={() => handover && setOpen((o) => !o)} />
            <Presence>
                {open && handover && (
                    <motion.div
                        key="handover"
                        initial={{ height: 0, opacity: 0 }}
                        animate={{ height: 'auto', opacity: 1 }}
                        exit={{ height: 0, opacity: 0 }}
                        className="overflow-hidden"
                    >
                        <HandoverSummary>
                            <Markdown entities={agentId}>{handover}</Markdown>
                        </HandoverSummary>
                    </motion.div>
                )}
            </Presence>
        </div>
    )
}

