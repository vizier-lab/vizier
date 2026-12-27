/**
 * A conversation's live voice call: the client, its view, and the actions
 * the composer's `CallRow` and its voice button need.
 *
 * The surface is design's: the call is a `CallRow` in the composer above the text, drawn like the
 * voice recorder, and the composer's Send turns into the voice icon while nothing is typed. This hook owns the
 * client and nothing else. There is no interrupt control: the way to stop the agent talking is to
 * speak (FR-020/FR-021 are deferred).
 */

import { useEffect, useRef, useState } from 'react'
import { create } from 'zustand'
import type { CallState } from '@vizier/design'
import { releaseForMessage } from '../../lib/browser/handoff'
import { CallBox } from '../../lib/liveVoice/box'
import type { ChatChoice } from '../../lib/modelOverride'
import { useConnection } from '../../stores/connection'
import { toast } from '../../stores/toasts'
import { useTurns } from '../../stores/turns'
import { LiveVoiceClient, type LiveVoiceView, type UtteranceEvent } from '../../lib/liveVoice/session'
import { WebAudioPlayer } from '../../lib/liveVoice/player'
import { withMessage } from '../../lib/liveVoice/outbox'
import { startCapture } from '../../lib/liveVoice/capture'
import { bindLiveVoice, endLiveVoice, followLiveVoiceConnection } from '../../lib/liveVoice/control'
import { callState } from '../../lib/liveVoice/words'
import { rememberSpokenReplies, spokenReplies } from '../../lib/remember'
import { holdModels, keepReply } from '../../lib/speech/device'
import type { VoiceTrouble } from '../../lib/speech/mouth'
import type { VoiceHere } from './useAgentVoice'

/** How often the call's level is sampled into its waveform: a bar every 60 ms, as the recorder. */
const LEVEL_EVERY_MS = 60
/** How many samples are kept: more bars than the widest composer holds. */
const MAX_LEVELS = 400
/** A reply's samples: ten minutes of speech, which is also how its time is counted. */
const MAX_REPLY_LEVELS = 10_000

/** How long the reply has been heard, from its samples. */
export const replySeconds = (reply: number[]) => (reply.length * LEVEL_EVERY_MS) / 1000

/**
 * The call's waveforms, apart from the call's view: they change every 60 ms, and only the call row
 * and the spoken reply's card draw them, so they are read there and nothing else re-renders. One
 * call per person at a time, so one store per tab.
 */
export const useCallLevels = create<{
    /** The sound as it is heard, newest last: the microphone, or the reply while it is spoken. */
    levels: number[]
    /** The reply being spoken now: its own sound, newest last. Empty until it speaks. */
    reply: number[]
}>(() => ({ levels: [], reply: [] }))

const resetLevels = () => useCallLevels.setState({ levels: [], reply: [] })

const OFF: LiveVoiceView = {
    state: 'off',
    thinking: false,
    thinkingMs: 0,
    elapsedMs: 0,
    level: 0,
    transcript: '',
    notice: null,
    micOpen: false,
    muted: false,
    spokenReplies: true,
    canSpeak: null,
    voiceTrouble: null,
}

/**
 * Draw one utterance in the thread: a voice message the moment its recording is kept,
 * its transcript when recognition has it, and gone again if it was never sent. The stored request
 * replaces the drawn one (`coveredByStored`), so a later read leaves one entry.
 */
const drawUtterance = (agentId: string, topicId: string, event: UtteranceEvent) => {
    const turns = useTurns.getState()
    switch (event.kind) {
        case 'heard':
            turns.adoptTurn(agentId, topicId, event.id, '', { filename: event.filename, content: { local: event.url } })
            break
        case 'transcribed':
            turns.adoptTurn(agentId, topicId, event.id, event.text)
            break
        case 'dropped':
            turns.dropAdopted(agentId, topicId, event.id)
            break
    }
}

/** What the message box beside a call holds, for the sentences said in it. */
export type CallDraft = {
    /** The box's draft (`draftKey`): its files and references go with a sentence. */
    draft: string | undefined
    /** The model and effort chosen there; `null` for the agent's own. */
    choice: ChatChoice | null
}

/** One client per open conversation; the session it drives lives on the server. */
const makeClient = (
    agentId: string,
    topicId: string,
    player: WebAudioPlayer,
    onView: (view: LiveVoiceView) => void,
    onHeard: () => void,
    message: () => CallDraft,
    voice: () => VoiceHere | undefined,
    before?: () => Promise<boolean>
) => {
    const box = new CallBox()
    const send = (frame: object) => {
        // A new call, or a connection that came back: what was on its way before gets no answer now.
        if ('live_voice_start' in frame) box.reset()
        return useConnection.getState().send(agentId, topicId, frame)
    }
    return new LiveVoiceClient({
        send: withMessage(send, {
            before,
            parts: (id) => ({ choice: message().choice, ...box.take(id, message().draft) }),
        }),
        player,
        openCapture: startCapture,
        onView,
        onUtterance: (event) => {
            if (event.kind === 'transcribed') {
                onHeard()
                // Only now is it a message: a cough takes the browser from nobody.
                releaseForMessage({ agentId, topicId })
            }
            if (event.kind !== 'heard') box.settle(event.id, event.kind === 'transcribed' && event.carried, message().draft)
            drawUtterance(agentId, topicId, event)
        },
        onRefused: (reason) => toast.error('Not sent', reason),
        endOfUtteranceMs: voice()?.endOfUtteranceMs,
        device: () => voice()?.device() ?? {},
        tell: (frame) => useConnection.getState().send(agentId, topicId, frame),
        // The words are in the thread already: without its recording a reply only can't be played again.
        onSpoken: (uid, samples) => void keepReply(agentId, topicId, uid, samples).catch(() => {}),
    })
}

export type LiveVoiceCall = {
    /** What the pill draws; `null` while there is no call and no ending to show. */
    state: CallState | null
    elapsedSeconds: number
    /** The agent is speaking a reply now (its card plays along, from `useCallLevels`). */
    speaking: boolean
    /** Why it ended or failed, in a few words. */
    reason?: string
    muted: boolean
    setMuted: (muted: boolean) => void
    /** What the person chose on this device: replies read aloud, or text only. */
    spokenReplies: boolean
    /** Absent for an agent with no voice: there is nothing to turn on. */
    setSpokenReplies?: (spoken: boolean) => void
    /** Why this computer stopped speaking the replies. */
    voiceTrouble: VoiceTrouble | null
    /** Whether a reply given now is read aloud: the person wants it, and the agent can. */
    repliesSpoken: boolean
    start: () => void
    end: () => void
    dismiss: () => void
}

export function useLiveVoice({
    agentId,
    topicId,
    voice,
    message,
    before,
}: {
    agentId: string
    /** No topic yet (a conversation not opened): no call. */
    topicId: string | undefined
    /** How the agent listens and speaks here; not known yet when absent. */
    voice?: VoiceHere
    /** What a message typed here now would carry, which a sentence carries too. */
    message: CallDraft
    /** Runs before each finished sentence is sent. False drops the sentence. */
    before?: () => Promise<boolean>
}): LiveVoiceCall {
    const [view, setView] = useState<LiveVoiceView>(OFF)
    const [dismissed, setDismissed] = useState(false)
    const client = useRef<LiveVoiceClient | null>(null)
    // Kept so the waveforms can read what the reply sounds like as it plays.
    const player = useRef<WebAudioPlayer | null>(null)
    const latest = useRef(before)
    latest.current = before
    const latestVoice = useRef(voice)
    latestVoice.current = voice
    const latestMessage = useRef(message)
    latestMessage.current = message
    const newClient = (topic: string) =>
        makeClient(
            agentId,
            topic,
            (player.current ??= new WebAudioPlayer()),
            setView,
            onHeard,
            () => latestMessage.current,
            () => latestVoice.current,
            before && (async () => latest.current?.() ?? true)
        )

    // How many utterances this call sent: once the call listens again after one, the stored page
    // is read back so the drawn utterance gives way to what the server wrote.
    const heard = useRef(0)
    const onHeard = () => {
        heard.current += 1
        // A new turn: the next reply's waveform starts empty.
        useCallLevels.setState({ reply: [] })
    }

    // Built on first use, never during render: an `AudioContext` is a resource, and a render that
    // is thrown away (StrictMode) must not create one.
    useEffect(() => {
        if (!topicId) return
        const bound = (client.current ??= newClient(topicId))
        bindLiveVoice(agentId, topicId, bound, setView)
        // Leaving the conversation ends the call and releases the microphone. The unmount
        // and the page close below both land in `endLiveVoice`: one leaving path.
        return () => {
            endLiveVoice(agentId, topicId, bound, 'left_conversation')
            client.current = null
            setView(OFF)
        }
    }, [agentId, topicId])

    // FR-033: the socket's own state reaches the call, so a dropped socket reads as reconnecting.
    useEffect(() => (topicId ? followLiveVoiceConnection(agentId, topicId) : undefined), [agentId, topicId])

    // The reply has been spoken and the call listens again: read the stored page back, so the
    // stand-ins give way to what the server wrote and nothing is drawn twice.
    useEffect(() => {
        if (!topicId || view.state !== 'listening' || !heard.current) return
        void useTurns.getState().refreshHistory(agentId, topicId)
    }, [view.state, agentId, topicId])

    // Closing the tab ends the call with a reason. Only `pagehide`: a hidden window keeps the
    // microphone.
    useEffect(() => {
        if (!topicId) return
        const onHide = () => endLiveVoice(agentId, topicId, client.current, 'left_conversation')
        window.addEventListener('pagehide', onHide)
        return () => window.removeEventListener('pagehide', onHide)
    }, [agentId, topicId])

    const start = () => {
        if (!topicId) return
        setDismissed(false)
        resetLevels()
        const next = (client.current ??= newClient(topicId))
        // Read at each start: another tab may have changed it since.
        next.setSpokenReplies(spokenReplies())
        void next.start()
    }

    // The waveform: the view's level, sampled at a steady pace while there is sound to draw. A
    // view changes on every analysis window and on everything else too, so it is sampled rather
    // than appended on change.
    // While the agent speaks the level is the reply's, read from the player; otherwise it is the
    // microphone's. The reply's own samples are kept apart too, for its card in the thread.
    const level = useRef(0)
    level.current = view.level
    const speaking = view.state === 'speaking'
    const sounding = view.state === 'listening' || view.state === 'waiting' || speaking
    useEffect(() => {
        if (!sounding) return
        const id = setInterval(() => {
            const now = speaking ? (player.current?.level() ?? 0) : level.current
            useCallLevels.setState(({ levels, reply }) => ({
                levels: [...levels.slice(-(MAX_LEVELS - 1)), now],
                reply: speaking ? [...reply.slice(-(MAX_REPLY_LEVELS - 1)), now] : reply,
            }))
        }, LEVEL_EVERY_MS)
        return () => clearInterval(id)
    }, [sounding, speaking])

    const state = callState(view.state)
    const over = state === 'ended' || state === 'failed'
    // Until the call's server says.
    const canSpeak = view.canSpeak ?? (!voice || voice.speaks === 'server' || voice.speaks === 'ready')

    const running = !!state && !over
    const { hears, speaks, hearing, voice: spoken } = voice ?? {}
    // The voice came to this computer while the call runs.
    useEffect(() => {
        if (running && state !== 'connecting') client.current?.deviceChanged()
    }, [running, state, speaks])
    useEffect(() => {
        if (!running) return
        return holdModels([hears === 'ready' && hearing, speaks === 'ready' && spoken].filter((need) => !!need))
    }, [running, hears, speaks, hearing, spoken])

    return {
        state: dismissed && over ? null : state,
        elapsedSeconds: Math.floor(view.elapsedMs / 1000),
        speaking,
        reason: over ? (view.notice ?? undefined) : undefined,
        muted: view.muted,
        setMuted: (muted) => client.current?.setMuted(muted),
        spokenReplies: view.spokenReplies,
        setSpokenReplies: canSpeak
            ? (spoken) => {
                  rememberSpokenReplies(spoken)
                  client.current?.setSpokenReplies(spoken)
              }
            : undefined,
        voiceTrouble: view.voiceTrouble,
        repliesSpoken: canSpeak && view.spokenReplies,
        start,
        // The person knows they ended it: only an ending they did not ask for is worth a row.
        end: () => {
            client.current?.stop('pressed_again')
            setDismissed(true)
        },
        dismiss: () => setDismissed(true),
    }
}
