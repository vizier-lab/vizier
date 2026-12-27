/** Where an agent's speech runs for the person at this window, and what is still missing for it. */

import type { AgentDetail, AgentSpeech } from '../../api/endpoints/agents'
import type { SpeechKind, SpeechRefusal, SpeechStatus } from '../../api/transport'

/** A speech model an agent uses on this computer. */
export type Need = { kind: SpeechKind; name: string; voice?: string }

export const needKey = ({ kind, name, voice = '' }: Need) => `${kind}/${name}/${voice}`

/**
 * One half of an agent's speech, here. `elsewhere`: it runs on the person's computer and this is a
 * browser. `missing`: it runs on this computer, once its model is downloaded.
 */
export type Half = 'off' | 'server' | 'ready' | 'missing' | 'elsewhere'

/** What a window needs to know of an agent to talk with it. */
export type AgentVoice = {
    speech: AgentSpeech
    /** A call works from any client. */
    live: boolean
    endOfUtteranceMs?: number
}

/** A server from before the field does all speech itself. */
export function voiceOf(detail: Pick<AgentDetail, 'speech' | 'stt' | 'tts' | 'live_voice' | 'live_voice_end_of_utterance_ms'>): AgentVoice {
    return {
        speech: detail.speech ?? { hears: { runs: detail.stt ? 'server' : 'off' }, speaks: { runs: detail.tts ? 'server' : 'off' } },
        live: detail.live_voice ?? false,
        endOfUtteranceMs: detail.live_voice_end_of_utterance_ms,
    }
}

export function hearingNeed({ hears }: AgentSpeech): Need | null {
    return hears.runs === 'device' && hears.model ? { kind: 'stt', name: hears.model } : null
}

export function voiceNeed({ speaks }: AgentSpeech): Need | null {
    return speaks.runs === 'device' && speaks.model ? { kind: 'tts', name: speaks.model, voice: speaks.voice } : null
}

/** `desktop`: this window is the app's, so it can hold models. */
export function halfOf(runs: AgentSpeech['hears']['runs'], need: Need | null, status: SpeechStatus | undefined, desktop: boolean): Half {
    if (runs !== 'device') return runs
    if (!desktop) return 'elsewhere'
    return need && status?.state === 'ready' ? 'ready' : 'missing'
}

/** What is still to come of some models. */
export const bytesLeft = (statuses: SpeechStatus[]) => statuses.reduce((n, s) => n + Math.max(0, s.bytes - s.done), 0)

/** "488 MB", "1.6 GB": in thousands, as the models' own pages and the system's disk settings count. */
export function modelSize(bytes: number): string {
    return bytes >= 1e9 ? `${(bytes / 1e9).toFixed(1)} GB` : `${Math.max(1, Math.round(bytes / 1e6))} MB`
}

/** "342 of 815 MB": both in the unit of the whole. */
export function modelProgress(done: number, bytes: number): string {
    if (bytes >= 1e9) return `${(done / 1e9).toFixed(1)} of ${modelSize(bytes)}`
    return `${Math.round(done / 1e6)} of ${modelSize(bytes)}`
}

/** What the app refused, whatever it threw. */
export function refusalOf(e: unknown): SpeechRefusal {
    if (e && typeof e === 'object' && 'code' in e) return e as SpeechRefusal
    return { code: 'failed', message: e instanceof Error ? e.message : String(e) }
}

/** Why a download ended, in a sentence. */
export function refusalWords(refusal: SpeechRefusal): string {
    switch (refusal.code) {
        case 'offline':
            return 'There’s no internet connection.'
        case 'no_space':
            return `Only ${modelSize(refusal.free)} is free, and ${modelSize(refusal.needed)} is needed.`
        case 'unsupported_model':
            return 'This app doesn’t have the agent’s speech model. Update the app, or ask the agent’s owner to choose another model.'
        case 'in_use':
            return 'The model is in use.'
        case 'failed':
            return 'The file didn’t arrive complete.'
        default:
            return 'The download stopped.'
    }
}
