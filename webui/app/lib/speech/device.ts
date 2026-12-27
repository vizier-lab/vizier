/** What this computer does with the models it has: listen, speak, and keep what it said. */

import type { AgentSpeech } from '../../api/endpoints/agents'
import { transport } from '../../api/transport'
import { useCapabilities } from '../../stores/capabilities'
import { useConnection } from '../../stores/connection'
import { useSpeech } from '../../stores/speech'
import { joinPcm16, pcm16ToFloat, replyAudioFrame, SAMPLE_RATE } from '../liveVoice/frames'
import type { DeviceSpeech } from '../liveVoice/session'
import { uploadFile } from '../upload'
import { encodeWav } from '../wavRecorder'
import { hearingNeed, needKey, voiceNeed, type Need } from './places'
import { segments } from './segments'

const isReady = (need: Need | null) => !!need && useSpeech.getState().statuses[needKey(need)]?.state === 'ready'

/** The halves of an agent's speech this computer can do at this moment. */
export function deviceSpeech(speech: AgentSpeech): DeviceSpeech {
    const app = transport.desktop?.speech
    if (!app) return {}
    const [hearing, voice] = [hearingNeed(speech), voiceNeed(speech)]
    return {
        ...(hearing && isReady(hearing) ? { hears: (recording: Blob) => app.transcribe(hearing.name, recording, speech.hears.language ?? undefined) } : {}),
        ...(voice && isReady(voice) ? { speaks: (text: string) => app.say(voice.name, text, voice.voice ?? '', speech.speaks.speed ?? 1) } : {}),
    }
}

/** The app forgets that a call uses a model after 45 seconds. */
const KEEP_EVERY_MS = 30_000

/** Keeps the models loaded, and safe from being deleted, until the returned function is called. */
export function holdModels(needs: Need[]): () => void {
    const app = transport.desktop?.speech
    if (!app || needs.length === 0) return () => {}
    const keep = (on: boolean) => needs.forEach((need) => void app.keep(need.kind, need.name, on).catch(() => {}))
    keep(true)
    const timer = setInterval(() => keep(true), KEEP_EVERY_MS)
    return () => {
        clearInterval(timer)
        keep(false)
    }
}

/** Stores what this computer said of a message as the message's recording. */
export async function keepReply(agentId: string, topicId: string, historyUid: string, samples: Int16Array): Promise<void> {
    const wav = encodeWav(pcm16ToFloat(samples), SAMPLE_RATE)
    const { filename, content } = await uploadFile(new File([wav], 'reply.wav', { type: 'audio/wav' }))
    const { local } = content as { local: string }
    useConnection.getState().send(agentId, topicId, replyAudioFrame(historyUid, filename, local))
}

/** Reads a reply aloud into a recording, for a message that asked for a spoken reply. */
export async function recordReply(agentId: string, topicId: string, historyUid: string, text: string): Promise<void> {
    const voice = useSpeech.getState().voices[agentId]
    const say = voice && deviceSpeech(voice.speech).speaks
    if (!say) return
    const limit = useCapabilities.getState().maxUploadBytes ?? Infinity
    const parts: Int16Array[] = []
    let bytes = 1024
    for (const segment of segments(text)) {
        const samples = await say(segment)
        // The file must be one the server takes: a very long reply is read as far as that goes.
        if ((bytes += samples.byteLength) > limit) break
        parts.push(samples)
    }
    if (parts.length > 0) await keepReply(agentId, topicId, historyUid, joinPcm16(parts))
}
