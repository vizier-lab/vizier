import { useEffect, useMemo } from 'react'
import { getAgent } from '../../api/endpoints/agents'
import { transport } from '../../api/transport'
import { deviceSpeech } from '../../lib/speech/device'
import { halfOf, hearingNeed, needKey, voiceNeed, voiceOf, type AgentVoice, type Half, type Need } from '../../lib/speech/places'
import type { DeviceSpeech } from '../../lib/liveVoice/session'
import { useSpeech } from '../../stores/speech'

/** How to talk with an agent from this window. */
export type VoiceHere = {
    hears: Half
    speaks: Half
    /** A live voice call can be offered, if only to say where it works. */
    live: boolean
    endOfUtteranceMs?: number
    hearing: Need | null
    voice: Need | null
    /** What this computer can do for the agent now. */
    device: () => DeviceSpeech
}

/** Offered while the agent's settings can't be read. A call is never offered on a guess. */
const GUESS: AgentVoice = { speech: { hears: { runs: 'server' }, speaks: { runs: 'server' } }, live: false }

/** Undefined until the agent is known. */
export function useAgentVoice(agentId: string): VoiceHere | undefined {
    const known = useSpeech((s) => s.voices[agentId])
    useEffect(() => {
        let alive = true
        getAgent(agentId).then(
            (detail) => alive && useSpeech.getState().know(agentId, voiceOf(detail)),
            () => alive && !useSpeech.getState().voices[agentId] && useSpeech.getState().know(agentId, GUESS)
        )
        return () => {
            alive = false
        }
    }, [agentId])

    const [hearing, voice] = useMemo(() => (known ? [hearingNeed(known.speech), voiceNeed(known.speech)] : [null, null]), [known])
    useEffect(() => {
        void useSpeech.getState().follow([hearing, voice].filter((need) => need !== null))
    }, [hearing, voice])
    const heard = useSpeech((s) => (hearing ? s.statuses[needKey(hearing)] : undefined))
    const spoken = useSpeech((s) => (voice ? s.statuses[needKey(voice)] : undefined))

    const desktop = !!transport.desktop
    const hears = known && halfOf(known.speech.hears.runs, hearing, heard, desktop)
    const speaks = known && halfOf(known.speech.speaks.runs, voice, spoken, desktop)
    return useMemo(
        () =>
            known &&
            hears &&
            speaks && {
                hears,
                speaks,
                live: known.live || known.speech.hears.runs === 'device',
                endOfUtteranceMs: known.endOfUtteranceMs,
                hearing,
                voice,
                device: () => deviceSpeech(known.speech),
            },
        [known, hears, speaks, hearing, voice]
    )
}
