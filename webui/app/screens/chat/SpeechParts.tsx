import { SpeechPanel, SpeechRow } from '@vizier/design'
import { bytesLeft, modelProgress, modelSize, needKey, refusalWords } from '../../lib/speech/places'
import { useSpeech, type SpeechAsk } from '../../stores/speech'
import type { VoiceHere } from './useAgentVoice'
import type { LiveVoiceCall } from './useLiveVoice'

/** A question or a reason opens in the box; how a download goes is a row. */
export const opensPanel = (ask: SpeechAsk | undefined) =>
    !!ask && (ask.stage === 'asking' || ask.stage === 'elsewhere' || (ask.stage === 'failed' && ask.error?.code === 'no_space'))

type Props = { agentId: string; agentName: string; ask: SpeechAsk }

const USE = { stt: 'Listening', tts: 'Speaking' }

/** Why speech needs the person before it can work here. */
export function SpeechAskPanel({ agentId, agentName: name, ask, bare }: Props & { bare?: boolean }) {
    const statuses = useSpeech((s) => s.statuses)
    const { dismiss, download } = useSpeech.getState()
    const close = () => dismiss(agentId)
    const missing = ask.needs.map((need) => statuses[needKey(need)]).filter((s) => s !== undefined && s.state !== 'ready')
    const left = bytesLeft(missing)
    const one = ask.needs.length === 1

    if (ask.stage === 'elsewhere')
        return (
            <SpeechPanel bare={bare} title={`Talking to ${name} needs the desktop app`} onClose={close}>
                {name} listens and speaks on your computer, and a browser can’t do that. Open this chat in the Vizier app. To talk here too, {name}’s owner can choose a hosted speech provider.
            </SpeechPanel>
        )
    if (ask.error?.code === 'no_space')
        return (
            <SpeechPanel bare={bare} title="Not enough disk space" action={{ label: 'Try again', onClick: () => void download(agentId) }} onClose={close}>
                {name}’s speech {one ? 'model needs' : 'models need'} {modelSize(left)}, and only {modelSize(ask.error.free)} is free. Free up at least{' '}
                {modelSize(Math.max(0, left - ask.error.free))}, then try again.
            </SpeechPanel>
        )
    const does = one ? (ask.needs[0].kind === 'stt' ? 'listens' : 'speaks') : 'listens and speaks'
    return (
        <SpeechPanel
            bare={bare}
            title={`Download ${name}’s speech ${one ? 'model' : 'models'}?`}
            models={missing.map((s) => ({ use: USE[s.kind], name: s.name, size: modelSize(s.bytes - s.done) }))}
            action={{ label: `Download ${modelSize(left)}`, onClick: () => void download(agentId) }}
            decline={{ label: 'Not now', onClick: close }}
            onClose={close}
        >
            {name} {does} on this computer, not on the server. You download the {one ? 'model once, for every agent that uses it' : 'models once, for every agent that uses them'}.
        </SpeechPanel>
    )
}

/** How the download goes, and what the person can do once it is over. */
export function SpeechAskRow({ agentId, ask, onCall, onRecord }: Omit<Props, 'agentName'> & { onCall?: () => void; onRecord?: () => void }) {
    const statuses = useSpeech((s) => s.statuses)
    const { cancel, dismiss, download } = useSpeech.getState()
    const close = { label: 'Dismiss', onClick: () => dismiss(agentId) }
    const after = (go: () => void) => () => {
        dismiss(agentId)
        go()
    }

    if (ask.stage === 'downloading') {
        const all = ask.needs.map((need) => statuses[needKey(need)]).filter((s) => s !== undefined)
        const [done, bytes] = [all.reduce((n, s) => n + s.done, 0), all.reduce((n, s) => n + s.bytes, 0)]
        return (
            <SpeechRow
                label="Downloading"
                progress={{ value: bytes ? (done / bytes) * 100 : 0, amount: modelProgress(done, bytes) }}
                close={{ label: 'Cancel download', onClick: () => cancel(agentId) }}
            />
        )
    }
    if (ask.stage === 'failed') {
        const unknown = ask.error?.code === 'unsupported_model'
        return (
            <SpeechRow
                failed
                label={unknown ? 'Can’t download' : 'Download failed'}
                note={ask.error && refusalWords(ask.error)}
                action={unknown ? undefined : { label: 'Try again', onClick: () => void download(agentId) }}
                close={close}
            />
        )
    }
    return ask.want === 'record' ? (
        <SpeechRow label="Ready to record" action={onRecord && { label: 'Record', onClick: after(onRecord) }} close={close} />
    ) : (
        <SpeechRow label="Ready to talk" action={onCall && { label: 'Start call', onClick: after(onCall) }} close={close} />
    )
}

/** Why the replies of a call that speaks on this computer come as text. Nothing while they are heard. */
export function useCallNote(agentId: string, agentName: string, voice: VoiceHere | undefined, call: LiveVoiceCall) {
    const asking = useSpeech((s) => !!s.asks[agentId])
    const over = !call.state || call.state === 'ended' || call.state === 'failed'
    if (over || !voice?.voice) return undefined
    if (call.voiceTrouble === 'slow') return 'Replies come as text. This computer is too slow to speak them.'
    if (call.voiceTrouble === 'failed') return `Replies come as text. ${agentName}’s voice stopped working on this computer.`
    if (voice.speaks !== 'missing') return undefined
    if (asking) return 'Replies come as text.'
    const need = voice.voice
    return (
        <>
            Replies come as text.{' '}
            <button type="button" className="text-fg underline underline-offset-2 hover:text-live" onClick={() => void useSpeech.getState().ask(agentId, 'voice', [need])}>
                Download {agentName}’s voice
            </button>{' '}
            to hear them.
        </>
    )
}
