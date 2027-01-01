import { CallChip } from '@vizier/design'
import { Fragment, type ReactNode } from 'react'
import type { ClientCallView, Turn } from '../../api/frames'
import { PAGE_TOOL_CATEGORY } from '../../lib/apps/pageTools'
import { findClientTool, visibleClientCalls, type ClientCallContext } from '../../lib/clientTools'

/** Tools registered only while their app or project is open. The trail already lists their calls. */
const TRAIL_ONLY = new Set(['app', PAGE_TOOL_CATEGORY, 'project'])

/** A call this WebUI has no renderer for (another client's, or an extension that is gone). */
export function ClientCallChip({ call }: { call: ClientCallView }) {
    const status = call.outcome?.status ?? 'pending'
    return <CallChip status={status as never} detail={`${call.name}${call.outcome?.status === 'error' ? ` · ${call.outcome.message}` : ''}`} />
}

/** The client tool calls of one turn, drawn by their tools' own renderers. */
export function renderClientCalls(
    turn: Turn,
    running: boolean,
    contextFor: (call: ClientCallView) => ClientCallContext
): ReactNode {
    // A tool this client provides but draws nothing for (a lookup like ui_components) leaves no
    // trace in the reply; only a call this client has no registration for gets a chip.
    const calls = visibleClientCalls(turn.clientCalls, running).filter((call) => {
        if (TRAIL_ONLY.has(call.category)) return false
        const registration = findClientTool(call.category, call.tool)
        return !registration || (registration.render && registration.placement !== 'trail')
    })
    if (calls.length === 0) return null
    return (
        <div className="flex flex-col gap-8">
            {calls.map((call) => {
                const render = findClientTool(call.category, call.tool)?.render
                return <div key={call.callId}>{render ? render(call, contextFor(call)) : <ClientCallChip call={call} />}</div>
            })}
        </div>
    )
}

const inTrail = (call: ClientCallView) => findClientTool(call.category, call.tool)?.placement === 'trail'

/** The last stretch of work that had started when the call was made, or -1. */
export function trailBlockOf(turn: Turn, call: ClientCallView): number {
    const at = call.at ? Date.parse(call.at) : Infinity
    let home = -1
    turn.blocks.forEach((block, i) => {
        if (block.kind === 'trail' && !(block.startedAt && Date.parse(block.startedAt) > at)) home = i
    })
    return home
}

/**
 * The views that sit under a turn's work: one per category, after the stretch of work that made
 * the category's last call.
 */
export function renderTrailCalls(
    turns: Turn[],
    turn: Turn,
    running: boolean,
    contextFor: (call: ClientCallView) => ClientCallContext,
    note?: (calls: ClientCallView[]) => ReactNode
): Map<number, ReactNode[]> {
    const views = new Map<number, ReactNode[]>()
    if (note) {
        const homes = turn.clientCalls.map((call) => trailBlockOf(turn, call))
        for (const at of new Set(homes)) {
            const said = note(turn.clientCalls.filter((_, i) => homes[i] === at))
            if (said) views.set(at, [<Fragment key={`${turn.key}-note`}>{said}</Fragment>])
        }
    }
    const placed = turn.clientCalls.filter(inTrail)
    if (placed.length === 0) return views
    const later = turns.slice(turns.findIndex((t) => t.key === turn.key) + 1)
    for (const category of new Set(placed.map((c) => c.category))) {
        const calls = placed.filter((c) => c.category === category)
        const last = calls[calls.length - 1]
        const node = findClientTool(category, last.tool)?.render?.(last, contextFor(last), {
            calls,
            latest: !later.some((t) => t.clientCalls.some((c) => c.category === category)),
            running,
            contextFor,
        })
        if (!node) continue
        const at = trailBlockOf(turn, last)
        views.set(at, [...(views.get(at) ?? []), <div key={`${turn.key}-${category}`}>{node}</div>])
    }
    return views
}
