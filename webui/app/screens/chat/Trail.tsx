import {
    ActivityTrail,
    CallArguments,
    CallGlyphIcon,
    Fold,
    Notice,
    RunDetail,
    ScriptCall,
    Thought,
    TrailCall,
} from '@vizier/design'
import { createContext, useContext, useEffect, useMemo, useState } from 'react'
import { highlightCode } from '../../lib/highlight'
import { useThinkingWord } from '../../lib/thinkingWords'
import type { ExecutionReport, TrailEvent } from '../../api/frames'
import { duration } from '../../lib/format'
import { latestIntent, miniDots, trailSummary } from '../../lib/trail'
import { useMobile } from '../../lib/useMobile'
import { detachedScript } from '../../api/endpoints/chat'
import type { DetachedScriptDetail } from '../../api/frames'
import { detachedReport, type DeliveredScript } from '../../lib/detached'
import { DetachedSource } from './detachedSource'
import { callItems, describeRun, EMPTY_CONTEXT, kindOf, toolRowLabel, workKinds, type ToolContext } from '../../lib/toolIcons'
import { useToolContext } from '../../lib/useToolContext'
import { usageCalls, type MediaCall } from '../../api/endpoints/usage'
import { mediaCallLine } from '../../lib/usage'

/** The agent's own tools, for naming the calls on its trail (and in a delivered script's record). */
const Tools = createContext<ToolContext>(EMPTY_CONTEXT)
/** The agent whose trail this is, for reading a step's media usage. */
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

/** Past this many steps a trail shows its newest and folds the rest behind a toggle. */
const VISIBLE = 8

function counts(trail: TrailEvent[]): string {
    const python = trail.filter((e) => e.kind === 'python').length
    const failed = trail.filter(
        (e) => e.kind === 'python' && e.report && !e.report.ok
    ).length
    const parts: string[] = []
    if (python)
        parts.push(
            `${python} step${python === 1 ? '' : 's'}${failed ? ` (${failed} failed)` : ''}`
        )
    const tools = trail.filter((e) => e.kind === 'tool').length
    if (tools) parts.push(`${tools} lookup${tools === 1 ? '' : 's'}`)
    const delivered = trail.filter((e) => e.kind === 'delivery').length
    if (delivered)
        parts.push(`${delivered} background result${delivered === 1 ? '' : 's'}`)
    const updates = trail.filter((e) => e.kind === 'worker_update').length
    if (updates) parts.push(`${updates} subagent update${updates === 1 ? '' : 's'}`)
    return parts.join(' · ')
}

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

/** One dot of the phone trail's summary line. */
function miniDot(
    event: TrailEvent,
    live: boolean
): 'done' | 'running' | 'failed' {
    if (event.kind === 'python') {
        const state = pythonState(event, live)
        return state === 'running'
            ? 'running'
            : state === 'done'
              ? 'done'
              : 'failed'
    }
    if (event.kind === 'delivery') return deliveryState(event.state) === 'done' ? 'done' : 'failed'
    if (event.kind === 'worker_update') return workerUpdateState(event.state) === 'failed' ? 'failed' : 'done'
    return event.kind === 'tool' && event.stopped ? 'failed' : 'done'
}

/** A delivered script's dot: done on its own, failed, or stopped by its time limit. */
function deliveryState(state: string) {
    if (state === 'succeeded') return 'done' as const
    if (state === 'timed out') return 'limit' as const
    return 'failed' as const
}

/** A worker update's dot: answered, asking (amber: it waits on the agent), or failed. */
function workerUpdateState(state: string) {
    if (state === 'answered') return 'done' as const
    if (state === 'asking') return 'limit' as const
    return 'failed' as const
}

/** One worker's answer, question or failure on the trail, or in the card of an update that woke the agent. */
export function WorkerUpdateRow({ update }: { update: WorkerUpdate }) {
    return (
        <TrailCall
            name={update.agent ? 'consultation' : 'subagent'}
            intent={update.agent ? `${update.agent} · ${update.position} · ${update.title}` : `${update.position} · ${update.title}`}
            state={workerUpdateState(update.state)}
            duration={`${update.handle} · ${update.state.replace('_', ' ')}`}
        >
            {update.body ? (
                <pre className="whitespace-pre-wrap break-words type-code-block text-soft">{update.body}</pre>
            ) : null}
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
    if (detail) return <Run report={detachedReport(detail)} code={detail.code} intent={null} />
    if (!source || failed)
        return body ? <pre className="whitespace-pre-wrap break-words type-code-block text-soft">{body}</pre> : null
    return <p className="type-small text-faint">Loading...</p>
}

/** One delivered script on the trail, or in the card of a delivery that woke the agent. */
export function DeliveryRow({ script }: { script: DeliveredScript }) {
    return (
        <TrailCall
            name="background"
            icon={<CallGlyphIcon glyph={{ icon: 'code' }} size={13} />}
            intent={script.intent}
            state={deliveryState(script.state)}
            duration={`${script.handle} · ${script.state} in ${script.took}`}
        >
            <DeliveredRun handle={script.handle} body={script.body} />
        </TrailCall>
    )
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
    return (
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
    )
}

function Event({ event, live }: { event: TrailEvent; live: boolean }) {
    const tools = useContext(Tools)
    switch (event.kind) {
        case 'thought':
            return <Thought>{event.text}</Thought>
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
}

/** Glyphs shown on the line before the rest are counted. */
const LINE_TOOLS = 3

/** The agent's working: live while it runs, folding to a summary row when it answers. */
export function Trail({
    trail,
    live,
    durationMs,
    failed,
    aborted,
    agentName,
    agentId,
    turnRunning,
}: Props) {
    const [all, setAll] = useState(false)
    const tools = useToolContext(agentId)
    // The line says what the agent is doing: the intent of its newest script, or, before it has
    // stated one, an idle word that changes while the turn works.
    const word = useThinkingWord(live)
    const intent = live ? latestIntent(trail) : null
    const mobile = useMobile()
    if (trail.length === 0 && !live) return null
    const hidden = !all && trail.length > VISIBLE ? trail.length - VISIBLE : 0
    const shown = hidden ? trail.slice(hidden) : trail
    // The words after the agent's name: "used its memory and browsed the web".
    const words = live
        ? intent ?? `is ${word}`
        : failed
          ? `failed${durationMs != null ? ` after ${duration(durationMs)}` : ''}`
          : aborted
            ? 'stopped'
            : 'worked'
    const sentence = agentName ? `${agentName} ${words}` : words.charAt(0).toUpperCase() + words.slice(1)
    const time = !failed && durationMs != null ? duration(durationMs) : undefined
    // The kinds of tool used; while it works, the one in use now is live.
    const { kinds, newest } = workKinds(trail, tools)
    const more = kinds.length - LINE_TOOLS

    return (
        <Tools.Provider value={tools}>
        <AgentOf.Provider value={agentId}>
        <ActivityTrail
            state={live ? 'live' : failed || aborted ? 'failed' : 'done'}
            // On a phone the name is in the one-line sentence rather than bold before it.
            title={mobile || !agentName ? sentence : words}
            agentName={mobile ? undefined : agentName}
            // A phone's one-line head has no room for the steps, so it counts them.
            counts={mobile ? counts(trail) || trailSummary(trail).replace('Reasoning · ', '') : time}
            tools={
                kinds.length > 0 ? (
                    <>
                        {kinds.slice(0, LINE_TOOLS).map((k) => (
                            <span
                                key={k.key}
                                className={live && k.key === newest ? 'flex text-live-text motion-safe:animate-pulse' : 'flex'}
                            >
                                <CallGlyphIcon glyph={k.glyph} size={13} />
                            </span>
                        ))}
                        {more > 0 && <span className="type-mono-xs">+{more}</span>}
                    </>
                ) : undefined
            }
            // Folded by default, live too: the line says what it is doing; the steps are a click away.
            defaultExpanded={false}
            // On a phone the head carries a dot per call instead of the spine, capped so a
            // hundred calls cannot stretch the line off the screen.
            mini={
                mobile
                    ? {
                          ...miniDots(
                              trail
                                  .filter(
                                      (e) =>
                                          e.kind === 'python' ||
                                          e.kind === 'tool' ||
                                          e.kind === 'delivery' ||
                                          e.kind === 'worker_update'
                                  )
                                  .map((e) => miniDot(e, live || !!turnRunning))
                          ),
                      }
                    : undefined
            }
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
