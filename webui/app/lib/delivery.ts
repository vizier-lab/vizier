import type { DeliveredScript } from './detached'
import type { WorkerUpdate } from './subagents'

/** One thing that came back to the conversation, in the words of its line. */
export type Arrival = {
    icon: 'code' | 'agent' | 'consult'
    /** "Background work", "Subagent", or the consulted agent. */
    subject: string
    /** "finished", "answered", "is asking". */
    words: string
    /** What it was about: the intent or the task. Said on a row among several, not on the line. */
    about: string
    failed: boolean
    asking: boolean
}

/** A row's label, where several arrived together and the task tells them apart. */
export const arrivalLabel = (a: Arrival) => `${a.subject} ${a.words}${a.about ? ` · ${a.about}` : ''}`

export function scriptArrival(script: DeliveredScript): Arrival {
    const ok = script.state === 'succeeded'
    return {
        icon: 'code',
        subject: 'Background work',
        words: ok ? 'finished' : script.state,
        about: script.intent,
        failed: !ok,
        asking: false,
    }
}

export function workerArrival(update: WorkerUpdate): Arrival {
    const asking = update.state === 'asking'
    return {
        icon: update.agent ? 'consult' : 'agent',
        subject: update.agent ?? 'Subagent',
        words: asking ? 'is asking' : update.state.replaceAll('_', ' '),
        about: update.title,
        failed: !asking && update.state !== 'answered',
        asking,
    }
}

/** The line over several that arrived together. */
export function arrivalsHead(all: Arrival[]): { subject: string; words: string; failed: boolean } {
    const failed = all.filter((a) => a.failed).length
    const asking = all.filter((a) => a.asking).length
    return {
        subject: `${all.length} ${asking ? 'updates' : 'results'}`,
        words: ['came back', asking && `${asking} asking`, failed && `${failed} failed`].filter(Boolean).join(' · '),
        // One failure among answers is said, not painted over the whole line.
        failed: failed === all.length,
    }
}
