import { AgentName, Sigil, StatusPanel, WorkAsked, WorkFace, WorkRow } from '@vizier/design'
import { useEffect, useMemo, useState } from 'react'
import type {
    ChatMessage,
    DetachedScriptDetail,
    DetachedScriptSnapshot,
    SubagentSnapshot,
    TrailEvent,
    Turn,
} from '../../api/frames'
import { detachedScript, subagent, subagentHistory } from '../../api/endpoints/chat'
import { detachedReport, scriptElapsed } from '../../lib/detached'
import { listScripts, listWorkers, scriptStatus, workerPending, workerStatus } from '../../lib/composerStatus'
import { replyText, requestText } from '../../lib/messages'
import { stopReasonText, workerElapsed } from '../../lib/subagents'
import { blockDurationMs, groupHistory, turnEvents } from '../../lib/trail'
import { assetSrc } from '../../lib/fileUrls'
import { useAgents } from '../../stores/agents'
import { Markdown } from '../shared/Markdown'
import { Run, RunTools, Trail, useLineGlyphs } from './Trail'

/** How often an unfinished worker's conversation is read again: its turns stream elsewhere. */
const POLL_MS = 2000

/** The conversation whose work is shown. */
export type WorkSource = { agentId: string; topicId: string; channel: string; agentName: string }

/** A script's record, read again whenever a frame says the script changed. */
function useScript(source: WorkSource, script: DetachedScriptSnapshot) {
    const [detail, setDetail] = useState<DetachedScriptDetail | null>(null)
    const [failed, setFailed] = useState(false)
    const { agentId, topicId, channel } = source
    useEffect(() => {
        let live = true
        detachedScript(agentId, topicId, script.id, channel)
            .then((d) => live && (setDetail(d), setFailed(false)))
            .catch(() => live && setFailed(true))
        return () => {
            live = false
        }
    }, [agentId, topicId, channel, script.id, script.state, script.tool_call_count, script.delivered])
    return { detail, failed }
}

/** A worker's own conversation, polled while it runs. */
function useWorkerHistory(source: WorkSource, id: string, snapshot: SubagentSnapshot | undefined) {
    const [entries, setEntries] = useState<ChatMessage[] | null>(null)
    const [failed, setFailed] = useState(false)
    const { agentId, topicId, channel } = source
    const state = snapshot?.state
    const updated = snapshot?.updated_at
    useEffect(() => {
        let live = true
        const read = () =>
            subagentHistory(agentId, topicId, id, channel)
                .then((h) => live && (setEntries(h ?? []), setFailed(false)))
                .catch(() => live && setFailed(true))
        void read()
        const timer = state === 'running' ? setInterval(read, POLL_MS) : undefined
        return () => {
            live = false
            if (timer) clearInterval(timer)
        }
    }, [agentId, topicId, channel, id, state, updated])
    const turns = useMemo(() => (entries ? groupHistory(entries) : null), [entries])
    return { turns, failed }
}

/** Whose work a row or a header is: its place among those hired, or the consulted agent. */
function useFace(worker: SubagentSnapshot | undefined) {
    const consultee = useAgents((s) => s.agents.find((a) => a.agent_id === worker?.consultee))
    if (!worker) return { face: undefined, name: undefined, nameText: undefined }
    if (!worker.consultee) return { face: <WorkFace>{worker.position}</WorkFace>, name: undefined, nameText: undefined }
    const nameText = consultee?.name ?? worker.consultee
    return {
        face: <Sigil agentId={worker.consultee} size="sm" image={assetSrc(consultee?.avatar_url)} />,
        name: <AgentName agentId={worker.consultee}>{nameText}</AgentName>,
        nameText,
    }
}

function ScriptRow({ source, script, now, onOpen }: { source: WorkSource; script: DetachedScriptSnapshot; now: number; onOpen: () => void }) {
    const { detail } = useScript(source, script)
    const running = script.state === 'running'
    const trail = useMemo<TrailEvent[]>(
        () => (detail ? [{ kind: 'python', id: detail.id, intent: null, code: null, report: detachedReport(detail) }] : []),
        [detail]
    )
    const tools = useLineGlyphs(source.agentId, trail, running)
    const status = scriptStatus(script)
    return (
        <WorkRow
            live={running}
            still={!running && !script.delivered && script.state !== 'cancelled'}
            words={script.intent}
            status={status?.text}
            failed={status?.failed}
            tools={tools}
            time={scriptElapsed(script, now)}
            onClick={onOpen}
        />
    )
}

export function ScriptList({
    source,
    scripts,
    now,
    onOpen,
}: {
    source: WorkSource
    scripts: DetachedScriptSnapshot[]
    now: number
    onOpen: (id: string) => void
}) {
    return (
        <ul className="flex flex-col gap-2">
            {listScripts(scripts).map((s) => (
                <li key={s.id}>
                    <ScriptRow source={source} script={s} now={now} onOpen={() => onOpen(s.id)} />
                </li>
            ))}
        </ul>
    )
}

/** One script as opening its step in the chat shows it. No cancel control: only the agent cancels. */
export function ScriptPanel({
    source,
    script,
    now,
    onBack,
    onClose,
}: {
    source: WorkSource
    script: DetachedScriptSnapshot
    now: number
    onBack?: () => void
    onClose: () => void
}) {
    const { detail, failed } = useScript(source, script)
    const note =
        script.state === 'running'
            ? null
            : script.state === 'cancelled'
              ? 'Cancelled by the agent · nothing delivered'
              : script.delivered
                ? `Delivered to ${source.agentName}`
                : `Finished, waiting to be delivered to ${source.agentName}`
    return (
        <StatusPanel title={script.intent} meta={scriptElapsed(script, now)} onBack={onBack} onClose={onClose}>
            <div className="flex flex-col gap-8 py-4">
                {detail ? (
                    <RunTools agentId={source.agentId}>
                        <Run report={detachedReport(detail)} code={detail.code} intent={null} />
                    </RunTools>
                ) : (
                    <p className="type-small text-faint">{failed ? "Couldn't load this script." : 'Loading...'}</p>
                )}
                <span className="type-mono-xs text-faint">{script.id}</span>
                {note && <p className="type-small text-faint">{note}</p>}
            </div>
        </StatusPanel>
    )
}

function WorkerRow({ source, worker, now, onOpen }: { source: WorkSource; worker: SubagentSnapshot; now: number; onOpen: () => void }) {
    const { turns } = useWorkerHistory(source, worker.id, worker)
    const running = worker.state === 'running'
    const trail = useMemo(() => turns?.flatMap(turnEvents) ?? [], [turns])
    const tools = useLineGlyphs(worker.consultee ?? source.agentId, trail, running)
    const { face, name } = useFace(worker)
    const status = workerStatus(worker, source.agentName)
    return (
        <WorkRow
            live={running}
            still={!running && workerPending(worker)}
            face={face}
            name={name}
            words={worker.task}
            status={status?.text}
            failed={status?.failed}
            tools={tools}
            time={workerElapsed(worker, now)}
            onClick={onOpen}
        />
    )
}

export function WorkerList({
    source,
    workers,
    now,
    onOpen,
}: {
    source: WorkSource
    workers: SubagentSnapshot[]
    now: number
    onOpen: (id: string) => void
}) {
    return (
        <ul className="flex flex-col gap-2">
            {listWorkers(workers).map((w) => (
                <li key={w.id}>
                    <WorkerRow source={source} worker={w} now={now} onOpen={() => onOpen(w.id)} />
                </li>
            ))}
        </ul>
    )
}

const ASK_CALLS = new Set(['ask_main_agent', 'ask_consulting_agent'])

/** The questions a stretch of work asked, said to the main agent. A worker asks from a script. */
function questionsOf(events: TrailEvent[]): string[] {
    return events.flatMap((e) =>
        e.kind === 'python'
            ? (e.report?.tool_calls ?? []).flatMap((c) =>
                  ASK_CALLS.has(c.name) && c.ok && typeof c.arguments?.question === 'string' ? [c.arguments.question] : []
              )
            : []
    )
}

function replyOf(turn: Turn): string | null {
    const response = turn.outcome?.content.Response?.content
    return (response && replyText(response)?.trim()) || null
}

/** One turn of a worker's conversation: its work as the chat draws it, then what it said. */
function WorkerTurn({ turn, who, live }: { turn: Turn; who: string; live: boolean }) {
    const reply = replyOf(turn)
    return (
        <>
            {turn.blocks.map((block, i) => {
                if (block.kind === 'message')
                    return (
                        <Markdown key={block.id} entities={who}>
                            {block.text}
                        </Markdown>
                    )
                if (block.kind !== 'trail') return null
                const running = live && i === turn.blocks.length - 1
                return (
                    <div key={i} className="flex flex-col gap-10">
                        <Trail trail={block.events} live={running} durationMs={blockDurationMs(block)} agentId={who} />
                        {questionsOf(block.events).map((q) => (
                            <Markdown key={q} entities={who}>
                                {q}
                            </Markdown>
                        ))}
                    </div>
                )
            })}
            {reply && <Markdown entities={who}>{reply}</Markdown>}
        </>
    )
}

/**
 * One worker or consultation as a small chat: what it was asked, what it did, what it said. No
 * stop or reply control: only the agent manages them.
 */
export function WorkerPanel({
    source,
    id,
    snapshot,
    now,
    onBack,
    onClose,
}: {
    source: WorkSource
    id: string
    /** From the conversation's list; absent for one that has left it, which is then read. */
    snapshot?: SubagentSnapshot
    now: number
    onBack?: () => void
    onClose: () => void
}) {
    const { agentId, topicId, channel, agentName } = source
    const [read, setRead] = useState<SubagentSnapshot | null>(null)
    const [missing, setMissing] = useState(false)
    const updated = snapshot?.updated_at
    // The list's snapshot cuts long text, so the whole task and result are read.
    useEffect(() => {
        let live = true
        subagent(agentId, topicId, id, channel)
            .then((w) => live && (setRead(w), setMissing(false)))
            .catch(() => live && setMissing(true))
        return () => {
            live = false
        }
    }, [agentId, topicId, channel, id, updated])
    const worker = snapshot ?? read ?? undefined
    const whole = read ?? snapshot
    const { turns, failed } = useWorkerHistory(source, id, worker)
    const { face, name, nameText } = useFace(worker)
    const who = worker?.consultee ?? agentId
    const kind = id.startsWith('c_') ? 'consultation' : 'worker'

    const unfinished = worker?.state === 'running' || worker?.state === 'asking'
    const said = turns?.some((t) => replyOf(t))
    const asked = turns?.some((t) => questionsOf(turnEvents(t)).includes(worker?.question ?? ''))

    return (
        <StatusPanel
            title={name ?? worker?.task ?? (kind === 'consultation' ? 'Consultation' : 'Subagent')}
            label={nameText}
            face={face}
            meta={worker ? workerElapsed(worker, now) : undefined}
            onBack={onBack}
            onClose={onClose}
        >
            <div className="flex flex-col gap-10 py-4">
                {whole && <WorkAsked>{whole.task}</WorkAsked>}
                {turns?.map((turn, i) => (
                    <div key={turn.key} className="flex flex-col gap-10">
                        {/* The first request is the task, shown above from the record. */}
                        {i > 0 && turn.request?.content.Request && (
                            <WorkAsked>{requestText(turn.request.content.Request.content)}</WorkAsked>
                        )}
                        <WorkerTurn turn={turn} who={who} live={worker?.state === 'running' && i === turns.length - 1} />
                    </div>
                ))}
                {!turns && (
                    <p className="type-small text-faint">{failed || missing ? `Couldn't load this ${kind}.` : 'Loading...'}</p>
                )}
                {/* No step carries the question: its script's record is not in yet. */}
                {worker?.state === 'asking' && worker.question && turns && !asked && (
                    <Markdown entities={who}>{worker.question}</Markdown>
                )}
                {worker?.state === 'asking' && <p className="type-small text-faint">Waiting for {agentName} to answer</p>}
                {!unfinished && turns && !said && whole?.result && <Markdown entities={who}>{whole.result}</Markdown>}
                {!unfinished && whole?.error && <p className="type-small whitespace-pre-wrap text-failed-text">{whole.error}</p>}
                {worker?.state === 'stopped' && (
                    <p className="type-small text-faint">
                        Stopped{worker.stop_reason ? ` · ${stopReasonText(worker.stop_reason, agentName)}` : ''}
                    </p>
                )}
                {worker && !unfinished && workerPending(worker) && (
                    <p className="type-small text-faint">Finished, waiting to be delivered to {agentName}</p>
                )}
            </div>
        </StatusPanel>
    )
}
