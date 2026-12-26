import {
    Composer as LibraryComposer,
    DropZone,
    UploadRow,
    UploadTile,
    VoiceRecorder,
    type ComposerCompanion,
    type UploadTileState,
    type ComposerRemote,
    type ComposerOpened,
    type ComposerWork,
    type MentionMenuItem,
    type SkillMenuItem,
} from '@vizier/design'
import { useCallback, useEffect, useRef, useState, type ReactNode } from 'react'
import { createPortal } from 'react-dom'
import { api } from '../../api/client'
import { aborted, ApiError, isAborted } from '../../api/transport'
import { entityToken, insertEntityLink } from '../../lib/entityLinks'
import { useAction } from '../../stores/actions'
import { isEntitySuggestion, suggestionsFor, useLinkTargets, type EntitySuggestion } from '../../stores/linkTargets'
import { skillDescription } from '../../lib/skillDescription'
import { useFileDrop } from '../../lib/useFileDrop'
import { useMobile } from '../../lib/useMobile'
import { useCapabilities } from '../../stores/capabilities'
import { toast } from '../../stores/toasts'
import { fileSize, overLimit, sentOf, uploadFile } from '../../lib/upload'
import { WavRecorder } from '../../lib/wavRecorder'
import type { VizierAttachment } from '../../api/frames'
import { useAgentAllows } from '../../lib/access'

const BUILTIN: SkillMenuItem[] = [
    {
        name: 'checkpoint',
        description: 'Hand the conversation over to a fresh context',
    },
    {
        name: 'lobotomy',
        description: 'Clear the conversation context without a handover',
    },
    { name: 'abort', description: 'Stop what the agent is doing' },
    { name: 'skills', description: "List this agent's skills" },
    { name: 'btw', description: 'Ask a side question that is never saved' },
]

/** A file of the message being written. */
type Pending = {
    id: number
    file: File
    state: UploadTileState
    /** How many of its bytes have gone. */
    sent: number
    /** Why it failed. */
    reason?: string
    /** Too large for this server when it was added: it is never sent. */
    refused?: boolean
    /** Where it is stored, once it is. */
    attachment?: VizierAttachment
    /** The picture itself, for its tile. */
    picture?: string
}

const DRAWN = /^image\/(png|jpe?g|gif|webp|avif|svg\+xml)$/

/** What stands on a tile for a file without a picture. */
const kindOf = (file: File): 'image' | 'video' | 'audio' | 'file' => {
    const kind = file.type.split('/')[0]
    return kind === 'image' || kind === 'video' || kind === 'audio' ? kind : 'file'
}

/** Why an upload failed, in the few words a tile has room for. */
function failure(e: unknown): string {
    if (e instanceof ApiError && e.code === 'unreachable') return 'Connection dropped'
    return e instanceof Error && e.message ? e.message : 'Not uploaded'
}

const files = (n: number) => (n === 1 ? '1 file' : `${n} files`)

type Props = {
    agentId: string
    agentName: string
    /** The agent has Speech-to-Text, so the mic is offered. */
    sttEnabled: boolean
    /** The agent has Text-to-Speech, so "Ask for a spoken reply" is offered. */
    ttsEnabled: boolean
    /** Starts a live voice call: Send shows the voice icon while nothing is typed. */
    /** A live voice call's row, drawn above the text. */
    call?: ReactNode
    onTalk?: () => void
    busy: boolean
    /** Why it can't send (the agent is down), in place of the placeholder. */
    disabledReason?: string
    /** The placeholder, in place of "Message <agent> …". */
    placeholder?: string
    onSend: (
        text: string,
        attachments: VizierAttachment[],
        spoken: boolean,
        /** Run it as a new turn after the one in progress (Ctrl/Cmd+Enter while busy, spec 062). */
        queue?: boolean
    ) => void
    onSendAudio: (attachment: VizierAttachment) => void
    onCommand: (command: 'abort' | 'checkpoint' | 'lobotomy') => void
    onStop: () => void
    /** `/btw <question>`: opens the side chat window, which asks `question` at once. */
    onSideChat?: (question: string) => void
    /** How full the model's context is: the ring beside Send. */
    context?: { used: number; window: number; detail?: string }
    /** No box of its own, and its host's tools and words in its row (the companion island). */
    bare?: boolean
    beforeTools?: ReactNode
    /** Just left of Send, in the context ring's place: the model picker. */
    beforeSend?: ReactNode
    companion?: ComposerCompanion
    remote?: ComposerRemote
    /** Work running behind the conversation, and what is open above the text. */
    work?: ComposerWork
    opened?: ComposerOpened | null
}

let pendingId = 1

const sum = (all: Pending[], of: (p: Pending) => number) => all.reduce((n, p) => n + of(p), 0)

/** The library Composer wired to uploads, voice and the slash menu. */

/** How many levels the recorder keeps: more than the widest composer has bars (a bar is 4px). */
const MAX_LEVELS = 400

export function Composer({
    agentId,
    agentName,
    sttEnabled,
    ttsEnabled,
    onTalk,
    call,
    busy,
    disabledReason,
    placeholder,
    onSend,
    onSendAudio,
    onCommand,
    onStop,
    onSideChat,
    context,
    companion,
    remote,
    work,
    opened,
    bare,
    beforeTools,
    beforeSend,
}: Props) {
    const mobile = useMobile()
    const [value, setValue] = useState('')
    const [pending, setPending] = useState<Pending[]>([])
    // The files as they are now, for a send that has been waiting for them.
    const latest = useRef(pending)
    const update = useCallback((next: (all: Pending[]) => Pending[]) => {
        latest.current = next(latest.current)
        setPending(latest.current)
    }, [])
    const patch = (id: number, change: Partial<Pending>) =>
        update((all) => all.map((p) => (p.id === id ? { ...p, ...change } : p)))
    // A file is on its way: its tile shows it and Send waits for it.
    const [uploading, setUploading] = useState(false)
    // A file didn't arrive, so the message was not sent.
    const [held, setHeld] = useState(false)
    const maxUploadBytes = useCapabilities((s) => s.maxUploadBytes)
    // A send in flight: a second one would upload the same files twice and send the message twice.
    const sending = useRef(false)
    // The upload of every file in flight, so one or all can be called off.
    const aborts = useRef(new Map<number, AbortController>())
    // The person called the whole send off.
    const called = useRef(false)
    const [skills, setSkills] = useState<SkillMenuItem[]>(BUILTIN)
    const [voice, setVoice] = useState<{
        mode: 'recording' | 'recorded'
        elapsed: number
        blob?: Blob
    } | null>(null)
    const [spoken, setSpoken] = useState(false)
    // The microphone while recording, newest last: the recorder's waveform moves with the voice.
    const [levels, setLevels] = useState<number[]>([])
    const [linkSuggestions, setLinkSuggestions] = useState<EntitySuggestion[] | null>(null)
    // Escape puts the menu away until the text changes.
    const [dismissedAt, setDismissedAt] = useState<string | null>(null)
    const suggestionRequest = useRef(0)
    const linkIndex = useLinkTargets((s) => s.byAgent[agentId])
    const refreshLinks = useLinkTargets((s) => s.refresh)
    const searchLinks = useLinkTargets((s) => s.search)

    // `[[` suggestions: the cached index filtered as the person types, refreshed
    // when the menu opens; a kind prefix with no local match falls back to the server's
    // search, debounced the same way.
    useEffect(() => {
        const token = entityToken(value)
        if (!token || dismissedAt === value) {
            setLinkSuggestions(null)
            return
        }
        if (!linkIndex) {
            void refreshLinks(agentId)
            return
        }
        const local = suggestionsFor(linkIndex, token.kind, token.query)
        if (local.length > 0 || !token.kind) {
            setLinkSuggestions(local)
            return
        }
        const id = ++suggestionRequest.current
        const timer = setTimeout(() => {
            void searchLinks(agentId, token.kind!, token.query).then((page) => {
                if (suggestionRequest.current !== id) return
                setLinkSuggestions(suggestionsFor(page, token.kind, token.query))
            })
        }, 120)
        return () => clearTimeout(timer)
    }, [value, dismissedAt, agentId, linkIndex, refreshLinks, searchLinks])

    const pickEntity = (item: EntitySuggestion) => {
        const token = entityToken(value)
        if (!token) return
        setValue(insertEntityLink(value, token.start, item.kind, item.name))
        setLinkSuggestions(null)
        input.current?.focus()
    }

    // A spoken reply needs the agent's Text-to-Speech; without it there is no switch to keep on.
    useEffect(() => {
        if (!ttsEnabled) setSpoken(false)
    }, [ttsEnabled])
    const input = useRef<HTMLInputElement>(null)
    const recorder = useRef<WavRecorder | null>(null)
    const timer = useRef<ReturnType<typeof setInterval> | null>(null)
    const [playing, setPlaying] = useState(false)
    const [progress, setProgress] = useState(0)
    const player = useRef<HTMLAudioElement | null>(null)

    // The recording, ready to listen back to before it is sent.
    const recordedBlob = voice?.blob
    useEffect(() => {
        setPlaying(false)
        setProgress(0)
        if (!recordedBlob) return
        const url = URL.createObjectURL(recordedBlob)
        const el = new Audio(url)
        player.current = el
        el.ontimeupdate = () =>
            setProgress(el.duration > 0 ? el.currentTime / el.duration : 0)
        el.onended = () => {
            setPlaying(false)
            setProgress(0)
        }
        return () => {
            el.pause()
            player.current = null
            URL.revokeObjectURL(url)
        }
    }, [recordedBlob])

    // The agent's own skills are part of its memory: someone shared only Chat is not asked them.
    const readsSkills = useAgentAllows(agentId, 'read_memory')
    useEffect(() => {
        let alive = true
        // The agent's own copy wins a slug, exactly as `use_skill` resolves it.
        const mine = readsSkills
            ? api.get<{ name: string; description: string }[]>(`/agents/${agentId}/skills`)
            : Promise.resolve([])
        const global = api.get<{ name: string; description: string }[]>('/skills')
        Promise.allSettled([mine, global]).then(
            ([mineRes, globalRes]) => {
                if (!alive) return
                const list = [
                    ...(mineRes.status === 'fulfilled' ? (mineRes.value ?? []) : []),
                    ...(globalRes.status === 'fulfilled' ? (globalRes.value ?? []) : []),
                ]
                const seen = new Set<string>()
                const skills = list
                    .filter((s) =>
                        seen.has(s.name) ? false : (seen.add(s.name), true)
                    )
                    // A catalogue paragraph, drawn on one line beside the name.
                    .map((s) => ({
                        name: s.name,
                        description: skillDescription(s.description),
                    }))
                setSkills([...BUILTIN, ...skills])
            }
        )
        return () => {
            alive = false
        }
    }, [agentId, readsSkills])

    // The commands that put a slash command in the box. A side question is asked with what is typed
    // already; a checkpoint takes no words, so a draft steps aside until it has run or is cleared.
    const box = useRef<HTMLDivElement>(null)
    const aside = useRef('')
    const change = (next: string) => {
        setValue(next || aside.current)
        if (!next) aside.current = ''
    }
    const put = (text: string) => {
        setValue(text)
        requestAnimationFrame(() => {
            const field = box.current?.querySelector('textarea')
            field?.focus()
            field?.setSelectionRange(field.value.length, field.value.length)
        })
    }
    const typing = !disabledReason && !voice
    useAction('side-question', typing && !!onSideChat && { detail: '/btw', run: () => put(/^\/btw\b/.test(value) ? value : `/btw ${value}`) })
    useAction(
        'checkpoint',
        typing && {
            detail: '/checkpoint',
            run: () => {
                if (value.trim() !== '/checkpoint') aside.current = value
                put('/checkpoint')
            },
        }
    )

    const add = useCallback(
        (added: File[]) =>
            update((all) => [
                ...all,
                ...added.map((file): Pending => {
                    const reason = overLimit(file.size, maxUploadBytes)
                    return {
                        id: pendingId++,
                        file,
                        sent: 0,
                        state: reason ? 'failed' : 'ready',
                        reason,
                        refused: !!reason,
                        picture: DRAWN.test(file.type) ? URL.createObjectURL(file) : undefined,
                    }
                }),
            ]),
        [maxUploadBytes, update]
    )

    const forget = (p: Pending) => p.picture && URL.revokeObjectURL(p.picture)
    useEffect(() => () => latest.current.forEach(forget), [])

    // The box is too small to aim at: the whole panel takes the files. The island is small itself.
    const drop = useFileDrop(box, add, bare)
    const dropZone = <DropZone look={bare ? 'overlay' : 'cover'} active={drop.over} hint="Files, images and audio" />

    /** Takes a file out of the message, calling off its upload when one is running. */
    const remove = (p: Pending) => {
        aborts.current.get(p.id)?.abort()
        forget(p)
        update((all) => all.filter((x) => x.id !== p.id))
    }

    const send = async (queue = false) => {
        // One send at a time: a second one would upload the same files again and send the message twice.
        if (sending.current) return
        const typed = value
        const text = typed.trim()
        // Before the command regex and before anything is uploaded or sent: a side chat is never saved.
        const btw = /^\/btw(?:\s+([\s\S]*))?$/.exec(text)
        if (btw) {
            // A throwaway question has no box of its own to type in: without one, leave `/btw`
            // in the composer so the question can be finished here.
            const question = btw[1]?.trim()
            if (!question) return
            onSideChat?.(question)
            change('')
            return
        }
        // Enter in the slash menu completes the name and calls this with what was typed so far:
        // `/b` is the menu's to complete (a second Enter then runs it), never a message.
        const partial = /^\/(\S*)$/.exec(text)?.[1]?.toLowerCase()
        if (
            partial !== undefined &&
            !skills.some((s) => s.name.toLowerCase() === partial) &&
            skills.some((s) => s.name.toLowerCase().includes(partial))
        )
            return
        const command = /^\/(checkpoint|lobotomy|abort)$/.exec(text)?.[1] as
            'abort' | 'checkpoint' | 'lobotomy' | undefined
        if (command) {
            onCommand(command)
            change('')
            return
        }
        // A refused file is not part of the message, and never holds it back.
        const batch = pending.filter((p) => !p.refused).map((p) => p.id)
        if (!text && batch.length === 0) return
        sending.current = true
        called.current = false
        setHeld(false)
        try {
            if (batch.length > 0) {
                setUploading(true)
                // One that is stored already is not sent again.
                await Promise.all(pending.filter((p) => batch.includes(p.id) && !p.attachment).map(upload))
            }
            // Called off: the text and the files are as they were.
            if (called.current) return
            // What is left of the message: a file taken out meanwhile doesn't go with it.
            const files = latest.current.filter((p) => batch.includes(p.id))
            if (files.some((p) => !p.attachment)) return setHeld(true)
            if (!text && files.length === 0) return
            onSend(text, files.map((p) => p.attachment!), spoken, queue)
            files.forEach(forget)
            update((all) => all.filter((p) => !batch.includes(p.id)))
            // Only the text that was sent is cleared: what was typed meanwhile stays.
            const draft = aside.current
            aside.current = ''
            setValue((current) => (current === typed ? draft : current))
        } finally {
            sending.current = false
            setUploading(false)
        }
    }

    /** Uploads one file and says on its tile how that goes. It never throws. */
    const upload = async (p: Pending) => {
        const stop = new AbortController()
        aborts.current.set(p.id, stop)
        patch(p.id, { state: 'sending', sent: 0, reason: undefined })
        try {
            const attachment = await uploadFile(p.file, {
                signal: stop.signal,
                // The form around the file is counted too, so its total is a little over the file's.
                onProgress: ({ sent, total }) =>
                    !stop.signal.aborted && patch(p.id, sent >= total ? { state: 'saving', sent: p.file.size } : { sent: Math.min(sent, p.file.size) }),
            })
            // Called off as it arrived: it is stored, but it is not wanted.
            if (stop.signal.aborted) throw aborted()
            patch(p.id, { state: 'sent', sent: p.file.size, attachment })
        } catch (e) {
            patch(p.id, isAborted(e) || stop.signal.aborted ? { state: 'ready', sent: 0 } : { state: 'failed', sent: 0, reason: failure(e) })
        } finally {
            aborts.current.delete(p.id)
        }
    }

    /** Calls every upload of the message off. What is stored already stays so. */
    const cancel = () => {
        called.current = true
        aborts.current.forEach((stop) => stop.abort())
    }

    const stopTimer = () => {
        if (timer.current) clearInterval(timer.current)
        timer.current = null
    }

    const startRecording = async () => {
        if (!navigator.mediaDevices?.getUserMedia || typeof MediaRecorder === 'undefined') {
            toast.error("Audio recording isn't available in this window.")
            return
        }
        try {
            const stream = await navigator.mediaDevices.getUserMedia({
                audio: true,
            })
            let rec: WavRecorder
            try {
                rec = await WavRecorder.start(stream)
            } catch (e) {
                stream.getTracks().forEach((t) => t.stop())
                throw e
            }
            recorder.current = rec
            setLevels([])
            rec.onlevel = (level) => setLevels((all) => [...all.slice(-(MAX_LEVELS - 1)), level])
            rec.onstop = (blob) => {
                stopTimer()
                setVoice((v) => (v ? { ...v, mode: 'recorded', blob } : v))
            }
            setVoice({ mode: 'recording', elapsed: 0 })
            timer.current = setInterval(
                () =>
                    setVoice((v) => (v ? { ...v, elapsed: v.elapsed + 1 } : v)),
                1000
            )
        } catch {
            toast.error(
                'Microphone unavailable',
                'Allow microphone access to record a voice message.'
            )
        }
    }

    useEffect(
        () => () => {
            stopTimer()
            recorder.current?.cancel()
        },
        []
    )

    /** Drops the recording, whether it is still being made or already listened back to. */
    const discardVoice = () => {
        recorder.current?.cancel()
        stopTimer()
        setVoice(null)
    }

    const sendVoice = async () => {
        // One send at a time, as with a message: a second one would upload the recording twice.
        if (sending.current) return
        // Sending mid-recording stops it first and sends what was recorded.
        const blob =
            voice?.mode === 'recording' ? recorder.current?.stop() : voice?.blob
        if (!blob) return
        sending.current = true
        setUploading(true)
        player.current?.pause()
        try {
            onSendAudio(
                await uploadFile(
                    new File([blob], 'voice-message.wav', { type: blob.type })
                )
            )
            setVoice(null)
        } catch (e) {
            toast.error(
                "Couldn't send the voice message",
                e instanceof Error ? e.message : undefined
            )
        } finally {
            sending.current = false
            setUploading(false)
        }
    }

    const going = pending.filter((p) => !p.refused)
    // Taking out what failed lets the message go.
    const waiting = held && going.some((p) => p.state === 'failed')

    return (
        <div
            ref={box}
            className="relative"
            onPaste={(e) => {
                const files = Array.from(e.clipboardData.files)
                if (files.length) add(files)
            }}
        >
            <LibraryComposer
                bare={bare}
                beforeTools={beforeTools}
                beforeSend={beforeSend}
                context={context}
                agentId={agentId}
                agentName={agentName}
                suggest={
                    dismissedAt === value
                        ? null
                        : linkSuggestions
                          ? {
                                label: 'Links',
                                query: entityToken(value)?.query ?? '',
                                items: linkSuggestions,
                                onPick: (item: MentionMenuItem) => {
                                    if (isEntitySuggestion(item)) pickEntity(item)
                                },
                                onDismiss: () => setDismissedAt(value),
                                emptyText: 'Nothing matches.',
                            }
                          : null
                }
                value={value}
                onValueChange={change}
                onSend={(options) =>
                    void (voice ? sendVoice() : send(options?.queue))
                }
                busy={busy}
                uploading={uploading}
                companion={companion}
                remote={remote}
                work={work}
                opened={opened}
                phone={mobile}
                onStop={onStop}
                disabledReason={disabledReason}
                placeholder={placeholder}
                skills={skills}
                mic={sttEnabled}
                recording={voice?.mode === 'recording'}
                onAttach={() => input.current?.click()}
                onMic={() =>
                    voice
                        ? recorder.current?.state === 'recording' &&
                          recorder.current.stop()
                        : void startRecording()
                }
                voice={
                    voice && (
                        <VoiceRecorder
                            mode={voice.mode}
                            elapsed={voice.elapsed}
                            levels={voice.mode === 'recording' ? levels : undefined}
                            onDiscard={discardVoice}
                            onStop={() => recorder.current?.stop()}
                            playing={playing}
                            progress={progress}
                            onPlayingChange={(p) => {
                                setPlaying(p)
                                if (p) void player.current?.play()
                                else player.current?.pause()
                            }}
                        />
                    )
                }
                overlay={bare ? dropZone : undefined}
                // A spoken reply needs the agent's Text-to-Speech: without it, no choice.
                spoken={ttsEnabled ? { on: spoken, onChange: setSpoken } : undefined}
                onTalk={onTalk}
                call={call}
                attachments={
                    pending.length > 0 ? (
                        <UploadRow label={files(pending.length)} held={waiting}>
                            {pending.map((p) => (
                                <UploadTile
                                    key={p.id}
                                    name={p.file.name}
                                    state={p.state}
                                    amount={p.state === 'sending' ? sentOf(p.sent, p.file.size) : fileSize(p.file.size)}
                                    progress={p.file.size ? p.sent / p.file.size : 0}
                                    reason={p.reason}
                                    picture={p.picture}
                                    kind={kindOf(p.file)}
                                    onRemove={() => remove(p)}
                                />
                            ))}
                        </UploadRow>
                    ) : undefined
                }
                sendable={going.length > 0}
                sending={
                    uploading && going.length > 0
                        ? {
                              files: going.filter((p) => p.state === 'sending' || p.state === 'saving').length,
                              amount: sentOf(sum(going, (p) => p.sent), sum(going, (p) => p.file.size)),
                              onCancel: cancel,
                          }
                        : undefined
                }
                held={waiting ? 'Message not sent. Press Send to try again, or remove the file.' : undefined}
            />
            {!bare && drop.area && createPortal(dropZone, drop.area)}
            <input
                ref={input}
                type="file"
                multiple
                hidden
                onChange={(e) => {
                    add(Array.from(e.target.files ?? []))
                    e.target.value = ''
                }}
            />
        </div>
    )
}
