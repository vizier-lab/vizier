// What this client says about itself, on every request it sends (`VizierRequest::client_context`).
//
// The agent cannot see the surface it is talking to: the same reply may be drawn here, read in a
// terminal, or pasted into Discord. This is how a channel says what it can render, so the agent
// spends a mermaid fence and a formula where they help and plain prose where they do not. The
// engine puts it at the head of the turn's context block — the first thing after the system
// prompts — and never stores it with the request, so it is a fact about now rather than a
// message the person typed.
import { declaredClientTools } from './clientTools'
import { topicNotes } from './topicNotes'
import { pausedNotes } from './uiPage/mounting'

/** The server keeps this many notes, and clips each. */
const MAX_NOTES = 8

/** At most `CLIENT_CONTEXT_MAX_ENTRIES` notes of `CLIENT_CONTEXT_MAX_BYTES` bytes each. */
export const CLIENT_CONTEXT: string[] = [
    'This client is the Vizier WebUI. It renders Markdown in full: a ```mermaid fence is drawn as a diagram, $…$ and $$…$$ as LaTeX, and other fenced code with syntax highlighting, wrapping long lines instead of scrolling sideways. A diagram or a formula is welcome where it says something prose cannot.',
]

/** A call says who its client is as it starts, and each sentence said in it is a request. */
const CALL_FRAMES = ['live_voice_start', 'live_voice_utterance_end']

/**
 * What every request frame carries: this client's tools and categories (client tools protocol
 * §1) and what it can render. Commands, reactions and tool results are not requests, so they
 * carry neither.
 */
export function withClientExtras(frame: object, topic?: string): object {
    for (const key of CALL_FRAMES) {
        if (key in frame) return { [key]: { ...(frame as Record<string, object>)[key], ...clientExtras(topic) } }
    }
    if (!('content' in frame) || (frame as { content: object }).content === null) return frame
    const content = (frame as { content: object }).content
    if ('command' in content) return frame
    return { ...frame, ...clientExtras(topic) }
}

/** This client's tools, categories and notes, as a request or a call's sentence carries them. */
export function clientExtras(topic?: string): object {
    const declared = declaredClientTools(topic)
    return {
        // A page of this conversation that froze the tab is told to the agent.
        client_context: topic ? [...CLIENT_CONTEXT, ...topicNotes(topic), ...pausedNotes(topic)].slice(0, MAX_NOTES) : CLIENT_CONTEXT,
        ...(declared.client_tools.length ? declared : {}),
    }
}
