// The calls this window is answering now, so one can be told that nobody waits for it any more.

type Running = { abort: AbortController; lent: boolean; deferrable: boolean }

const running = new Map<string, Map<string, Running>>()

/** Note a call of a conversation (`topicKey`) as running; its signal is aborted by a cancel. */
export function beginCall(topic: string, callId: string, lent: boolean, deferrable = false): AbortSignal {
    const calls = running.get(topic) ?? new Map<string, Running>()
    running.set(topic, calls)
    const abort = new AbortController()
    calls.set(callId, { abort, lent, deferrable })
    return abort.signal
}

export function endCall(topic: string, callId: string) {
    const calls = running.get(topic)
    calls?.delete(callId)
    if (!calls?.size) running.delete(topic)
}

export function cancelCall(topic: string, callId: string) {
    running.get(topic)?.get(callId)?.abort.abort()
}

/** Cancel what runs for messages from other devices, and leave this device's own calls. */
export function cancelLentCalls(topic: string) {
    for (const call of running.get(topic)?.values() ?? []) if (call.lent) call.abort.abort()
}

/** The connection is gone, so the answers can't arrive: only a deferrable call is still waited for. */
export function cancelCalls(topic: string) {
    for (const call of running.get(topic)?.values() ?? []) if (!call.deferrable) call.abort.abort()
}
