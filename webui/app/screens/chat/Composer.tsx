import {
    Attachment,
    Composer as LibraryComposer,
    DropZone,
    Icon,
    Tooltip,
    VoiceRecorder,
    type MentionMenuItem,
    type SkillMenuItem,
} from '@vizier/design'
import { useCallback, useEffect, useRef, useState, type ReactNode } from 'react'
import { api } from '../../api/client'
import { entityToken, insertEntityLink } from '../../lib/entityLinks'
import { useAction } from '../../stores/actions'
import { isEntitySuggestion, suggestionsFor, useLinkTargets, type EntitySuggestion } from '../../stores/linkTargets'
import { skillDescription } from '../../lib/skillDescription'
import { useMobile } from '../../lib/useMobile'
import { toast } from '../../stores/toasts'
import { fileSize, MAX_UPLOAD_BYTES, uploadEach, uploadFile } from '../../lib/upload'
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

type Pending = {
    id: number
    file: File
    state: 'ready' | 'uploading' | 'failed'
    reason?: string
}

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
    /** How full the model's context is: the ring in the tool row. */
    context?: { used: number; window: number; detail?: string }
    /** A new, empty conversation: the idle box invites a first message. */
    inviting?: boolean
    /** At the right of the line under the box, beside the busy hint: the model picker. */
    footTrailing?: ReactNode
    /** No box of its own, and its host's tools and words in its row (the companion island). */
    bare?: boolean
    beforeTools?: ReactNode
    beforeSend?: ReactNode
    /** Omit the line under the box (the keys hint and upload status), e.g. in an app's side chat. */
    hideHint?: boolean
}

let pendingId = 1

/** The library Composer wired to uploads, voice and the slash menu. */

/** Under the composer: what Enter does now. While the agent works, Enter adds to its reply and
 * Ctrl/Cmd+Enter waits for it to finish. Never on a phone, which has no such keys. */
function KeysHint({ busy }: { busy: boolean }) {
    const mac = typeof navigator !== 'undefined' && /Mac|iPhone|iPad/.test(navigator.platform || navigator.userAgent)
    return busy
        ? <>Enter to add to this reply · {mac ? '⌘ Enter' : 'Ctrl+Enter'} to send once it's done</>
        : <>Enter to send · Shift+Enter for a new line</>
}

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
    inviting,
    footTrailing,
    hideHint,
    bare,
    beforeTools,
    beforeSend,
}: Props) {
    const mobile = useMobile()
    const [value, setValue] = useState('')
    const [pending, setPending] = useState<Pending[]>([])
    // A file is on its way: the chips show it and Send waits for it.
    const [uploading, setUploading] = useState(false)
    // A send in flight: a second one would upload the same files twice and send the message twice.
    const sending = useRef(false)
    // The upload of every file in flight, so a chip taken out mid-upload can be called off.
    const aborts = useRef(new Map<number, AbortController>())
    // The chips taken out while their upload ran: a finished upload isn't sent anyway.
    const removed = useRef(new Set<number>())
    const [skills, setSkills] = useState<SkillMenuItem[]>(BUILTIN)
    const [dragging, setDragging] = useState(false)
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

    const add = useCallback((files: File[]) => {
        const tooBig = files.filter((file) => file.size > MAX_UPLOAD_BYTES)
        if (tooBig.length) {
            toast.error(
                tooBig.length === 1
                    ? `${tooBig[0].name} is over 25 MB`
                    : `${tooBig.length} files are over 25 MB`,
                'They were not attached.'
            )
        }
        setPending((p) => [
            ...p,
            ...files.map((file): Pending =>
                file.size > MAX_UPLOAD_BYTES
                    ? {
                          id: pendingId++,
                          file,
                          state: 'failed',
                          reason: 'over 25 MB',
                      }
                    : { id: pendingId++, file, state: 'ready' }
            ),
        ])
    }, [])

    /** Takes a chip out of the composer, calling off its upload when one is running. */
    const remove = (id: number) => {
        removed.current.add(id)
        aborts.current.get(id)?.abort()
        aborts.current.delete(id)
        setPending((all) => all.filter((x) => x.id !== id))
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
        const ready = pending.filter((p) => p.state === 'ready')
        if (!text && ready.length === 0) return
        // A message of its own goes out at once; only files take a moment.
        const hasFiles = ready.length > 0
        sending.current = true
        if (hasFiles) setUploading(true)
        removed.current.clear()
        try {
            const uploads = ready.map((p) => {
                const controller = new AbortController()
                aborts.current.set(p.id, controller)
                return { id: p.id, file: p.file, signal: controller.signal }
            })
            // The chips say the upload is running while it does.
            setPending((all) =>
                all.map((p) => (p.state === 'ready' ? { ...p, state: 'uploading' } : p))
            )
            const outcomes = await uploadEach(uploads, (file, signal) =>
                uploadFile(file, signal)
            )
            const uploaded: VizierAttachment[] = []
            const failed: string[] = []
            for (const outcome of outcomes) {
                if (outcome.attachment) {
                    // A file taken out mid-upload isn't sent, even if its upload finished anyway.
                    if (!removed.current.has(outcome.id)) uploaded.push(outcome.attachment)
                } else if (outcome.reason) {
                    failed.push(outcome.reason)
                }
            }
            // The files that made it leave the composer; the ones that didn't say why.
            setPending((all) =>
                all.flatMap((p) => {
                    const outcome = outcomes.find((o) => o.id === p.id)
                    if (!outcome) return [p]
                    if (outcome.attachment && !removed.current.has(p.id)) return []
                    if (outcome.reason)
                        return [{ ...p, state: 'failed' as const, reason: outcome.reason }]
                    return [p]
                })
            )
            if (uploaded.length === 0 && failed.length > 0) {
                // Nothing made it: the text and the files stay, so the send can be tried again.
                toast.error("Couldn't upload the attachment", failed[0])
                return
            }
            onSend(text, uploaded, spoken, queue)
            // Only the text that was sent is cleared: what was typed meanwhile stays.
            const draft = aside.current
            aside.current = ''
            setValue((current) => (current === typed ? draft : current))
            if (failed.length) {
                toast.error(
                    failed.length === 1
                        ? "Couldn't upload an attachment"
                        : `Couldn't upload ${failed.length} attachments`,
                    failed[0]
                )
            }
        } finally {
            sending.current = false
            setUploading(false)
            aborts.current.clear()
        }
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

    return (
        <div
            ref={box}
            className="relative"
            onDragEnter={(e) => {
                if (e.dataTransfer.types.includes('Files')) setDragging(true)
            }}
            onDragLeave={(e) => {
                if (!e.currentTarget.contains(e.relatedTarget as Node))
                    setDragging(false)
            }}
            onDragOver={(e) => e.preventDefault()}
            onDrop={() => setDragging(false)}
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
                inviting={inviting}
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
                                footer: '↑↓ to move · Tab or Enter to insert · Esc to close',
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
                hint={
                    hideHint ? undefined : uploading ? (
                        'Uploading…'
                    ) : !mobile && !voice ? (
                        <KeysHint busy={busy} />
                    ) : undefined
                }
                footTrailing={footTrailing}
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
                overlay={
                    <DropZone
                        look="overlay"
                        active={dragging}
                        hint="Files, images and audio"
                        onFiles={(files) => {
                            setDragging(false)
                            add(files)
                        }}
                    />
                }
                afterTools={
                    // A spoken reply needs the agent's Text-to-Speech: without it, no toggle.
                    ttsEnabled && (
                        <Tooltip label="Ask for a spoken reply">
                            <button
                                type="button"
                                aria-label="Ask for a spoken reply"
                                aria-pressed={spoken}
                                onClick={() => setSpoken((on) => !on)}
                                className={`flex size-28 items-center justify-center rounded-sm hover:bg-raised ${
                                    spoken ? 'text-live hover:text-live' : 'text-muted hover:text-fg'
                                }`}
                            >
                                <Icon name="volume-2" />
                            </button>
                        </Tooltip>
                    )
                }
                onTalk={onTalk}
                call={call}
                attachments={
                    pending.length > 0 ? (
                        <>
                            {pending.map((p) => (
                                <Attachment
                                    key={p.id}
                                    name={p.file.name}
                                    state={p.state}
                                    detail={p.reason ?? fileSize(p.file.size)}
                                    onRemove={() => remove(p.id)}
                                />
                            ))}
                        </>
                    ) : undefined
                }
            />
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
