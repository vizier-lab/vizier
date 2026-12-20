import { AudioPlayer } from '@vizier/design'
import type { ReactNode } from 'react'
import type { VizierAttachment } from '../../api/frames'
import { artifactContentUrl } from '../../api/endpoints/artifacts'
import { relativeToApi } from '../../api/transport'
import { assetPath } from '../../lib/fileUrls'
import { FileStrip } from '../shared/FileStrip'
import { Deliveries, type DeliveredFile } from './Deliveries'
import { Audio, Video, asMarkdown } from '../shared/Players'
import { replySeconds, useCallLevels } from './useLiveVoice'
import type { Spoken } from '../../lib/messages'

const EXT = (name: string) => name.split('.').pop()?.toLowerCase() ?? ''
const IMAGE = new Set(['png', 'jpg', 'jpeg', 'gif', 'webp', 'svg', 'avif'])
const AUDIO = new Set(['mp3', 'wav', 'ogg', 'oga', 'm4a', 'webm', 'opus', 'flac'])
const VIDEO = new Set(['mp4', 'mov', 'mkv', 'm4v'])
const MIME: Record<string, string> = { csv: 'text/csv', md: 'text/markdown', txt: 'text/plain', json: 'application/json', pdf: 'application/pdf' }

/**
 * The same recording, however it was carried across: the same object, or the same file among
 * ones that came apart on the way (a page read back from the server).
 */
const sameRecording = (a: VizierAttachment, b: VizierAttachment) =>
    a === b || (a.filename === b.filename && JSON.stringify(a.content) === JSON.stringify(b.content))

export function attachmentUrl(a: VizierAttachment): string | null {
    const c = a.content as {
        local?: string
        url?: string
        artifact?: { agent_id: string; artifact_id: string; available?: boolean }
    }
    if (c.artifact) {
        if (c.artifact.available === false) return null
        return artifactContentUrl(c.artifact.agent_id, c.artifact.artifact_id)
    }
    // An upload's `local` is a path on the engine, which only the transport knows how to address;
    // a `url` is somebody else's, and is loaded as it is.
    if (c.local) return assetPath(c.local)
    return c.url ?? null
}

/**
 * Where the attachment's bytes are under the API, for the transport to fetch. Null for one that isn't
 * ours to fetch: a remote URL, or an artifact that has gone.
 */
export function attachmentPath(a: VizierAttachment): string | null {
    const c = a.content as { local?: string; artifact?: { agent_id: string; artifact_id: string; available?: boolean } }
    if (c.artifact) {
        if (c.artifact.available === false) return null
        return `/agents/${c.artifact.agent_id}/artifacts/${encodeURIComponent(c.artifact.artifact_id)}/content`
    }
    return c.local ? relativeToApi(c.local) : null
}

/**
 * A live voice reply still being spoken: the player waits for its recording, the
 * transcript is already readable. The stored recording replaces it with a real player.
 */
export function PendingAudio({
    transcript,
    speaking,
}: {
    transcript: string
    /** The call is speaking it now: the waveform plays along with the reply's own sound. */
    speaking?: boolean
}) {
    const reply = useCallLevels((s) => s.reply)
    return (
        <AudioPlayer
            pending
            live={!!speaking}
            levels={speaking ? reply.slice(-400) : undefined}
            playing={false}
            onPlayingChange={() => {}}
            position={speaking ? replySeconds(reply) : 0}
            duration={0}
            transcript={asMarkdown(transcript)}
            defaultShowTranscript
        />
    )
}

/**
 * What a message carries. A person's files are a row of small cards in their bubble (`onSurface`),
 * with audio and video as players. What the agent hands over in its reply (`delivered`) is lifted
 * off the page as deliveries; only a spoken reply's own recording stays a plain player.
 */
export function ReplyMedia({
    attachments,
    spoken,
    transcribing,
    openTranscript,
    onSurface,
    delivered,
}: {
    attachments: VizierAttachment[]
    /**
     * The recording that carries words, and the words themselves. They belong to that one
     * recording, so a file the agent attached beside its reply is shown without a transcript:
     * the prose it wrote is the reply, not what some audio in it says.
     */
    spoken?: Spoken | null
    /** A live voice message just heard: its transcript is on its way. */
    transcribing?: boolean
    /** A spoken reply: its transcript shows as it arrives, without a press. */
    openTranscript?: boolean
    /** In a person's bubble: the cards stand off its colour. */
    onSurface?: boolean
    /** The agent's reply: its files are deliveries. */
    delivered?: boolean
}) {
    const players: ReactNode[] = []
    const files: DeliveredFile[] = []
    attachments.forEach((a, i) => {
        const url = attachmentUrl(a)
        const ext = EXT(a.filename)
        const c = a.content as { artifact?: { available?: boolean } }
        // The words belong to the recording they were said in: only that one shows them.
        const words = spoken && sameRecording(spoken.attachment, a) ? spoken : null
        if (delivered && !words && (url || c.artifact?.available === false))
            files.push({
                key: url ?? `unavailable-${i}-${a.filename}`,
                name: a.filename,
                mimeType: IMAGE.has(ext) ? `image/${ext}` : MIME[ext],
                path: attachmentPath(a),
                src: url,
                failed: !url,
            })
        else if (url && AUDIO.has(ext)) {
            players.push(
                <Audio
                    key={url}
                    src={url}
                    transcript={words?.transcript ?? undefined}
                    transcribing={words ? transcribing : undefined}
                    openTranscript={words ? openTranscript : undefined}
                />,
            )
        } else if (url && VIDEO.has(ext)) players.push(<Video key={url} a={a} src={url} />)
        else if (url || c.artifact?.available === false)
            files.push({
                key: url ?? `unavailable-${i}-${a.filename}`,
                name: a.filename,
                mimeType: IMAGE.has(ext) ? `image/${ext}` : MIME[ext],
                path: attachmentPath(a),
                src: IMAGE.has(ext) ? url : null,
                failed: !url,
            })
    })
    if (players.length === 0 && files.length === 0) return null
    return (
        <div className="flex max-w-full min-w-0 flex-col gap-8">
            {players}
            {delivered ? <Deliveries files={files} /> : <FileStrip files={files} onSurface={onSurface} />}
        </div>
    )
}
