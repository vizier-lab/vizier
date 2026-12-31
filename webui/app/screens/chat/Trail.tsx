import {
    ActivityTrail,
    AgentName,
    CallArguments,
    CallGlyphIcon,
    DeliveryLine,
    Fold,
    Icon,
    LiveTool,
    Notice,
    RunDetail,
    ScriptCall,
    Thought,
    TextLink,
    TrailCall,
    TrailItem,
} from '@vizier/design'
import { createContext, useContext, useEffect, useMemo, useState, type ReactNode } from 'react'
import { highlightCode } from '../../lib/highlight'
import { useThinkingWord } from '../../lib/thinkingWords'
import type { ExecutionReport, TrailEvent } from '../../api/frames'
import { duration } from '../../lib/format'
import { latestIntent } from '../../lib/trail'
import { detachedScript } from '../../api/endpoints/chat'
import type { DetachedScriptDetail } from '../../api/frames'
import { detachedReport, type DeliveredScript } from '../../lib/detached'
import { DetachedSource } from './detachedSource'
import { Markdown } from '../shared/Markdown'
import { OpenWork } from './openWork'
import { arrivalLabel, arrivalsHead, scriptArrival, workerArrival, type Arrival } from '../../lib/delivery'
import { namedWorkers } from '../../lib/composerStatus'
import { callItems, describeRun, EMPTY_CONTEXT, kindOf, toolRowLabel, workKinds, type ToolContext } from '../../lib/toolIcons'
import { useToolContext } from '../../lib/useToolContext'
import { usageCalls, type MediaCall } from '../../api/endpoints/usage'
import { mediaCallLine } from '../../lib/usage'

/** The agent's own tools, for naming the calls on its trail (and in a delivered script's record). */
const Tools = createContext<ToolContext>(EMPTY_CONTEXT)
/** The agent whose trail this is, for a step's color and media usage. */
const AgentOf = createContext<string | undefined>(undefined)

/**
 * The media calls one script made, with their cost. Mounted only when the
 * step is opened, so it is asked for then; nothing is drawn when the step made none, or when the
 * usage cannot be read.
 */
function StepCost({ callId }: { callId?: string }) {
    const agentId = useContext(AgentOf)
    const [calls, setCalls] = useState<MediaCall[]>([])
    useEffect(() => {
        if (!agentId || !callId) return
        let live = true
        usageCalls(agentId, [callId])
            .then((r) => live && setCalls(r.calls[callId] ?? []))
            .catch(() => {})
        return () => {
            live = false
        }
    }, [agentId, callId])
    if (calls.length === 0) return null
    return (
        <ul aria-label="Media usage" className="flex flex-col gap-2">
            {calls.map((c, i) => (
                <li key={i} className="type-mono-xs text-faint">
                    {mediaCallLine(c)}
                </li>
            ))}
        </ul>
    )
}
import type { WorkerUpdate } from '../../lib/subagents'

/** A thought on one line, without the Markdown marks providers write their reasoning with. */
const plainLine = (text: string) => text.replace(/[*#`]+/g, '').trim()

/** Past this many steps a trail shows its newest and folds the rest behind a toggle. */
const VISIBLE = 8

/** Argument names that say what a call was about, in the order they are looked for. */
const HEADLINE_KEYS = ['query', 'q', 'path', 'url', 'title', 'name', 'number', 'id']

/** The one argument shown beside a call, cut short, and how many others it has. */
function headline(args: Record<string, unknown>): { text: string; more: number } {
    const entries = Object.entries(args)
    const shown = (v: unknown) => typeof v === 'string' || typeof v === 'number'
    const found =
        HEADLINE_KEYS.map((k) => entries.find(([key, v]) => key === k && shown(v))).find(Boolean) ??
        entries.find(([, v]) => typeof v === 'string' && v.length <= 80) ??
        entries.find(([, v]) => shown(v))
    if (!found) return { text: '', more: entries.length }
    const raw = typeof found[1] === 'string' ? `"${found[1]}"` : String(found[1])
    return { text: raw.length > 48 ? raw.slice(0, 47) + '…' : raw, more: entries.length - 1 }
}

function pythonState(
    event: Extract<TrailEvent, { kind: 'python' }>,
    live: boolean
) {
    if (event.stopped) return 'failed' as const
    // Detached: it handed back a handle at once, and its own outcome arrives later.
    if (event.detachedId) return 'done' as const
    if (!event.report) return live ? ('running' as const) : ('failed' as const)
    if (event.report.error?.kind === 'limit') return 'limit' as const
    return event.report.ok ? ('done' as const) : ('failed' as const)
}

/** The workers a run's calls name (a wait, a read), each as a way into its conversation: one
 * waited for has no delivery row of its own. */
function WorkerLinks({ ids }: { ids: string[] }) {
    const work = useContext(OpenWork)
    if (!work || ids.length === 0) return null
    return (
        <ul className="flex flex-col items-start gap-4">
            {ids.map((id) => (
                <li key={id} className="max-w-full">
                    <TextLink onClick={() => work.open(id)}>{work.title(id) ?? `Open ${id}`}</TextLink>
                </li>
            ))}
        </ul>
    )
}

const arrivalIcon = (a: Arrival) => <Icon name={a.icon} size={13} />

/** What a worker brought, read where it arrived: its task and what it said, with the way into the whole conversation. */
function UpdateDetail({ update }: { update: WorkerUpdate }) {
    const work = useContext(OpenWork)
    return (
        <div className="flex flex-col items-start gap-6">
            {update.title && <p className="type-small text-faint [overflow-wrap:anywhere]">{update.title}</p>}
            {update.body && (
                <Markdown size="document" tone="muted">
                    {update.body}
                </Markdown>
            )}
            {work && <TextLink onClick={() => work.open(update.handle)}>Open conversation</TextLink>}
        </div>
    )
}

/** One worker's answer, question or failure, as a row: on the trail, or among several that arrived. */
export function WorkerUpdateRow({ update }: { update: WorkerUpdate }) {
    const arrival = workerArrival(update)
    return (
        <TrailCall label={arrivalLabel(arrival)} icon={arrivalIcon(arrival)} state={arrival.failed ? 'failed' : 'done'}>
            <UpdateDetail update={update} />
        </TrailCall>
    )
}

/** A delivered script's own record (code, calls, result), read when its row opens. */
function DeliveredRun({ handle, body }: { handle: string; body: string }) {
    const source = useContext(DetachedSource)
    const [detail, setDetail] = useState<DetachedScriptDetail | null>(null)
    const [failed, setFailed] = useState(false)
    useEffect(() => {
        if (!source) return
        let live = true
        detachedScript(source.agentId, source.topicId, handle)
            .then((d) => live && setDetail(d))
            .catch(() => live && setFailed(true))
        return () => {
            live = false
        }
    }, [source, handle])
    if (detail)
        return (
            <>
                <Run report={detachedReport(detail)} code={detail.code} intent={null} />
                {/* What the agent calls it by, when its reply mentions it. */}
                <p className="type-mono-xs text-faint">{handle}</p>
            </>
        )
    if (!source || failed)
        return body ? <pre className="whitespace-pre-wrap break-words type-code-block text-soft">{body}</pre> : null
    return <p className="type-small text-faint">Loading...</p>
}

/** One delivered script, as a row: on the trail, or among several that arrived. */
export function DeliveryRow({ script }: { script: DeliveredScript }) {
    const arrival = scriptArrival(script)
    return (
        <TrailCall
            label={arrivalLabel(arrival)}
            icon={arrivalIcon(arrival)}
            state={arrival.failed ? 'failed' : 'done'}
            duration={script.took}
        >
            <DeliveredRun handle={script.handle} body={script.body} />
        </TrailCall>
    )
}

/** What a delivery that woke an idle agent brought: one quiet line over the turn that answers it. */
export function Arrivals({ scripts, workers }: { scripts: DeliveredScript[]; workers: WorkerUpdate[] }) {
    const all = [...scripts.map(scriptArrival), ...workers.map(workerArrival)]
    if (all.length === 0) return null
    if (all.length === 1) {
        const [only] = all
        const script = scripts[0]
        const update = workers[0]
        return (
            <DeliveryLine
                subject={only.icon === 'consult' ? <AgentName agentId={only.subject}>{only.subject}</AgentName> : only.subject}
                words={only.words}
                failed={only.failed}
                tools={arrivalIcon(only)}
                time={script?.took}
            >
                {script ? (
                    <TrailItem className="flex flex-col gap-4">
                        <DeliveredRun handle={script.handle} body={script.body} />
                    </TrailItem>
                ) : (
                    <TrailItem>
                        <UpdateDetail update={update} />
                    </TrailItem>
                )}
            </DeliveryLine>
        )
    }
    const head = arrivalsHead(all)
    return (
        <DeliveryLine
            subject={head.subject}
            words={head.words}
            failed={head.failed}
            tools={[...new Map(all.map((a) => [a.icon, a])).values()].map((a) => (
                <Icon key={a.icon} name={a.icon} size={13} />
            ))}
        >
            {scripts.map((script) => (
                <DeliveryRow key={script.handle} script={script} />
            ))}
            {workers.map((update) => (
                <WorkerUpdateRow key={update.handle} update={update} />
            ))}
        </DeliveryLine>
    )
}

/** Names a run's calls by the agent's own tools, where a run is drawn outside a trail. */
export function RunTools({ agentId, children }: { agentId: string; children: ReactNode }) {
    return <Tools.Provider value={useToolContext(agentId)}>{children}</Tools.Provider>
}

export function Run({
    report,
    code,
    intent,
}: {
    report: ExecutionReport | null
    code: string | null
    intent: string | null
}) {
    const tools = useContext(Tools)
    const e = report?.error
    const source = code ?? ''
    const result =
        report && report.result != null && !e
            ? JSON.stringify(report.result, null, 2)
            : undefined
    // Once per run: a live trail re-renders as each step arrives, and re-highlighting a long
    // script every frame is exactly what a plain block never had to pay for.
    const codeTokens = useMemo(() => highlightCode(source, 'python'), [source])
    const resultTokens = useMemo(
        () => (result ? highlightCode(result, 'json') : undefined),
        [result]
    )
    const named = [...new Set((report?.tool_calls ?? []).flatMap((c) => namedWorkers(c.arguments)))]
    return (
        <>
        <WorkerLinks ids={named} />
        <RunDetail
            description={intent ?? undefined}
            code={source}
            codeTokens={codeTokens}
            callCount={report?.tool_calls.length}
            output={report?.stdout || undefined}
            result={result}
            resultTokens={resultTokens}
            traceback={
                e && e.kind !== 'limit'
                    ? { where: e.kind, message: e.message, full: e.traceback }
                    : undefined
            }
            limit={
                e?.kind === 'limit'
                    ? { title: e.message, detail: e.limit ?? '' }
                    : undefined
            }
            calls={report?.tool_calls.length ? report.tool_calls.map((c) => {
                const head = c.arguments ? headline(c.arguments) : null
                const args = c.arguments
                return (
                    <ScriptCall
                        key={c.seq}
                        name={c.name}
                        icon={<CallGlyphIcon glyph={kindOf(c.name, tools).glyph} size={12} />}
                        state={c.ok ? 'ok' : 'failed'}
                        duration={duration(c.duration_ms)}
                        args={head?.text || undefined}
                        more={head?.more || undefined}
                        details={
                            args && Object.keys(args).length > 0 ? (
                                <CallArguments
                                    value={args}
                                    onCopy={() => void navigator.clipboard?.writeText(JSON.stringify(args, null, 2))}
                                />
                            ) : undefined
                        }
                    />
                )
            }) : undefined}
        />
        </>
    )
}

function Event({ event, live }: { event: TrailEvent; live: boolean }) {
    const agentId = useContext(AgentOf)
    const tools = useContext(Tools)
    switch (event.kind) {
        case 'thought':
            return (
                <Thought preview={plainLine(event.text)}>
                    <Markdown size="document" tone="muted">
                        {event.text}
                    </Markdown>
                </Thought>
            )
        case 'tool':
            return (
                <TrailCall
                    label={toolRowLabel(event.name, event.args, tools)}
                    icon={<CallGlyphIcon glyph={kindOf(event.name, tools).glyph} size={13} />}
                    state={event.stopped ? 'failed' : 'lookup'}
                />
            )
        case 'delivery':
            return <DeliveryRow script={event} />
        case 'worker_update':
            return <WorkerUpdateRow update={event} />
        case 'python': {
            const state = pythonState(event, live)
            const time = event.detachedId
                ? 'in the background'
                : event.report
                  ? duration(event.report.duration_ms)
                  : undefined
            // Marked by what the run used most; the other kinds are counted beside its time.
            const used = callItems(event.report, tools)
            // In words: the intent the agent stated, or a sentence made from what the run used.
            return (
                <TrailCall
                    label={event.intent || describeRun(event.report, tools)}
                    // A script that called no tool still ran code.
                    icon={<CallGlyphIcon glyph={used[0]?.glyph ?? { icon: 'code' }} size={13} />}
                    more={used.length > 1 ? used.length - 1 : undefined}
                    state={state}
                    agentId={agentId}
                    duration={time}
                >
                    {event.detachedId ? (
                        <Notice compact>
                            Running in the background as {event.detachedId}. Its result arrives as a later step.
                        </Notice>
                    ) : event.stopped ? (
                        <Notice compact tone="failed">
                            Stopped before it finished.
                        </Notice>
                    ) : event.report || event.code ? (
                        <>
                            <Run
                                report={event.report}
                                code={event.code}
                                intent={null}
                            />
                            <StepCost callId={event.callId} />
                        </>
                    ) : null}
                </TrailCall>
            )
        }
    }
}

type Props = {
    trail: TrailEvent[]
    live: boolean
    /** Milliseconds the turn took, once it ended. */
    durationMs?: number
    failed?: boolean
    aborted?: boolean
    /** The agent's name, leading the line. */
    agentName?: string
    /** The agent whose trail this is: its functions and MCP servers name the calls. */
    agentId?: string
    /**
     * The turn is still running, though this trail is finished: a call in it with no report yet is
     * waiting rather than failed.
     */
    turnRunning?: boolean
    /** The agent stopped to wait for the person, so the line says so and stands still. */
    waiting?: boolean
    /** What it is doing now, for a host that knows, until the agent gives its work words of its own. */
    doing?: string
}

/** Glyphs shown on the line before the rest are counted. */
const LINE_TOOLS = 3

/** The kinds of tool used; while it works, the one in use now is live, in the agent's color when given one. */
function glyphs(trail: TrailEvent[], tools: ToolContext, live: boolean, agentId?: string): ReactNode {
    const { kinds, newest } = workKinds(trail, tools)
    if (kinds.length === 0) return undefined
    const more = kinds.length - LINE_TOOLS
    return (
        <>
            {kinds.slice(0, LINE_TOOLS).map((k) =>
                live && k.key === newest ? (
                    <LiveTool key={k.key} agentId={agentId}>
                        <CallGlyphIcon glyph={k.glyph} size={13} />
                    </LiveTool>
                ) : (
                    <span key={k.key} className="flex">
                        <CallGlyphIcon glyph={k.glyph} size={13} />
                    </span>
                )
            )}
            {more > 0 && <span className="type-mono-xs">+{more}</span>}
        </>
    )
}

/** A line of work's glyphs, for a row that is not itself a trail. */
export function useLineGlyphs(agentId: string, trail: TrailEvent[], live: boolean): ReactNode {
    return glyphs(trail, useToolContext(agentId), live)
}

/** The agent's working: live while it runs, folding to a summary row when it answers. */
export function Trail({
    trail,
    live: running,
    waiting,
    durationMs,
    failed,
    aborted,
    agentName,
    agentId,
    turnRunning,
    doing,
}: Props) {
    const [all, setAll] = useState(false)
    const tools = useToolContext(agentId)
    const live = running && !waiting
    // The line says what the agent is doing: the intent of its newest script, or, before it has
    // stated one, an idle word that changes while the turn works.
    const word = useThinkingWord(live)
    const intent = live ? latestIntent(trail) : null
    if (trail.length === 0 && !live) return null
    const hidden = !all && trail.length > VISIBLE ? trail.length - VISIBLE : 0
    const shown = hidden ? trail.slice(hidden) : trail
    // The words after the agent's name: "used its memory and browsed the web".
    const words = waiting
        ? 'is waiting for you'
        : live
        ? intent ?? doing ?? `is ${word}`
        : failed
          ? `failed${durationMs != null ? ` after ${duration(durationMs)}` : ''}`
          : aborted
            ? 'stopped'
            : 'worked'
    const sentence = agentName ? `${agentName} ${words}` : words.charAt(0).toUpperCase() + words.slice(1)
    const time = !failed && durationMs != null ? duration(durationMs) : undefined
    return (
        <Tools.Provider value={tools}>
        <AgentOf.Provider value={agentId}>
        <ActivityTrail
            // Stopping is the person's choice, not a failure.
            state={live ? 'live' : failed ? 'failed' : 'done'}
            title={agentName ? words : sentence}
            agentId={agentId}
            agentName={agentName && agentId ? <AgentName agentId={agentId}>{agentName}</AgentName> : agentName}
            counts={time}
            tools={glyphs(trail, tools, live, agentId)}
            // Folded by default, live too: the line says what it is doing; the steps are a click away.
            defaultExpanded={false}
        >
            {hidden > 0 && (
                <Fold
                    label={`${hidden} earlier steps`}
                    onClick={() => setAll(true)}
                />
            )}
            {all && trail.length > VISIBLE && (
                <Fold
                    label="show fewer"
                    aria-expanded
                    onClick={() => setAll(false)}
                />
            )}
            {shown.map((e) => {
                // The steps stay direct children of the list: the spine's
                // not-last rule needs them as siblings. ActivityTrail animates
                // their arrival while live.
                return <Event key={e.id} event={e} live={live || !!turnRunning} />
            })}
        </ActivityTrail>
        </AgentOf.Provider>
        </Tools.Provider>
    )
}
