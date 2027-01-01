import { useEffect, useMemo, useState } from 'react'
import type { BrowserKey } from '../../api/transport'
import { caption, lastAsk, type Ask } from '../../lib/browser/cards'
import type { HandoffContext } from '../../lib/browser/handoff'
import type { LiveBrowser } from '../../lib/browser/live'
import { groupHistory } from '../../lib/trail'
import { topicKey } from '../../stores/connection'
import { useTurns } from '../../stores/turns'

/** The agent thinks between two steps on a page; it still has the page meanwhile. */
const BETWEEN_STEPS_MS = 8000

const NONE: never[] = []

/** What the agent does in the browser it shares with the person, and what it asks of them there. */
export function useAgentBrowsing(key: BrowserKey, browser: LiveBrowser | undefined) {
    const { agentId, topicId } = key
    const topic = useTurns((s) => s.topics[topicKey(agentId, topicId)])
    const running = (topic?.phase ?? 'idle') !== 'idle'
    const entries = topic?.entries ?? NONE
    // Only the latest turn: a message sent since then has answered what an older one asked.
    const calls = useMemo(() => groupHistory(entries).at(-1)?.clientCalls.filter((c) => c.category === 'browser') ?? [], [entries])

    const [busy, setBusy] = useState(false)
    const working = browser?.state === 'working'
    useEffect(() => {
        if (!running) return setBusy(false)
        if (working) return setBusy(true)
        const rest = setTimeout(() => setBusy(false), BETWEEN_STEPS_MS)
        return () => clearTimeout(rest)
    }, [running, working])

    const stopTurn = () => {
        if (running) useTurns.getState().command(agentId, topicId, 'abort')
    }
    const found = lastAsk(calls)
    const ask: Ask | undefined = found?.handoff === 'waiting' ? found : undefined
    const context: HandoffContext = {
        key,
        ask,
        stopTurn,
        saveState: (state) => ask && useTurns.getState().saveClientState(agentId, topicId, ask.call.callId, state),
        sendEvent: (text, data) => useTurns.getState().clientEvent(agentId, topicId, text, data, ask?.call.callId),
    }
    const last = calls[calls.length - 1]
    return {
        busy,
        doing: last && caption(last),
        ask,
        context,
        stop: () => {
            stopTurn()
            setBusy(false)
        },
    }
}
