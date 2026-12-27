import { AudioPlayer, VideoPlayer } from '@vizier/design'
import { useEffect, useRef, useState } from 'react'
import type { VizierAttachment } from '../../api/frames'
import { audioLevels } from '../../lib/audioLevels'
import { useNear } from '../../lib/useNear'
import { Markdown } from './Markdown'

/** A spoken message's transcript, parsed: the agent speaks the same markdown it would have written. */
export const asMarkdown = (text: string | undefined) =>
    text ? (
        <Markdown size="document" tone="muted">
            {text}
        </Markdown>
    ) : undefined

export function Audio({
    src,
    path,
    transcript,
    transcribing,
    openTranscript,
    bare,
}: {
    src: string
    /** Where its bytes are under the API, to draw its sound; without one the display stays still. */
    path?: string | null
    transcript?: string
    transcribing?: boolean
    /** The transcript starts open: a spoken reply. */
    openTranscript?: boolean
    /** Inside a card that draws its own box. */
    bare?: boolean
}) {
    const el = useRef<HTMLAudioElement>(null)
    const [playing, setPlaying] = useState(false)
    const [position, setPosition] = useState(0)
    const [duration, setDuration] = useState(0)
    const [speed, setSpeed] = useState(1)
    const [levels, setLevels] = useState<number[]>()
    const box = useRef<HTMLDivElement>(null)
    const near = useNear(box)
    useEffect(() => {
        if (!near || !path) return
        let alive = true
        void audioLevels(path).then((l) => alive && setLevels(l))
        return () => {
            alive = false
        }
    }, [near, path])
    return (
        <div ref={box} className="max-w-full min-w-0">
            <audio
                ref={el}
                src={src}
                preload="metadata"
                onLoadedMetadata={(e) => setDuration(Number.isFinite(e.currentTarget.duration) ? e.currentTarget.duration : 0)}
                onTimeUpdate={(e) => setPosition(e.currentTarget.currentTime)}
                onEnded={() => setPlaying(false)}
            />
            <AudioPlayer
                playing={playing}
                onPlayingChange={(p) => {
                    setPlaying(p)
                    if (p) void el.current?.play()
                    else el.current?.pause()
                }}
                position={position}
                duration={duration}
                levels={levels}
                speed={speed}
                onSpeedChange={(s) => {
                    setSpeed(s)
                    if (el.current) el.current.playbackRate = s
                }}
                transcript={asMarkdown(transcript)}
                transcribing={transcribing}
                defaultShowTranscript={openTranscript}
                bare={bare}
            />
        </div>
    )
}

export function Video({ a, src }: { a: Pick<VizierAttachment, 'filename'>; src: string }) {
    const [on, setOn] = useState(false)
    return on ? (
        <video src={src} controls autoPlay className="max-h-360 w-full rounded-lg" />
    ) : (
        <VideoPlayer title={`Play ${a.filename}`} caption={a.filename} onPlay={() => setOn(true)} />
    )
}
