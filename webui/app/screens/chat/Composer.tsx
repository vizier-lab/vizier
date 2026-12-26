import {
    Attachment,
    Composer as LibraryComposer,
    DropZone,
    ReferenceChip,
    VoiceRecorder,
    type ComposerCompanion,
    type ComposerRemote,
    type ComposerOpened,
    type ComposerWork,
    type MentionMenuItem,
    type SkillMenuItem,
} from '@vizier/design'
import { useCallback, useEffect, useId, useRef, useState, type ReactNode } from 'react'
import { createPortal } from 'react-dom'
import { api } from '../../api/client'
import { entityToken, insertEntityLink } from '../../lib/entityLinks'
import { useAction } from '../../stores/actions'
import { isEntitySuggestion, suggestionsFor, useLinkTargets, type EntitySuggestion } from '../../stores/linkTargets'
import { skillDescription } from '../../lib/skillDescription'
import { useFileDrop } from '../../lib/useFileDrop'
import { useMobile } from '../../lib/useMobile'
import { draftFiles, draftReferences, draftText, useDrafts, type DraftFile } from '../../stores/chatDrafts'
import { toast } from '../../stores/toasts'
import { referenceLabel, type Reference } from '../../lib/references'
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

type Props = {
    /** The conversation what is typed here belongs to (`draftKey`). Left out, it lasts as long as the box. */
    draft?: string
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
        queue?: boolean,
        /** What the message is about. */
        references?: Reference[]
    ) => void
    onSendAudio: (attachment: VizierAttachment, references?: Reference[]) => void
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

// Both outlive the box: a send can still be uploading when the person opens another conversation.
/** Drafts with a send in flight: a second one would upload the same files and send the message twice. */
const sending = new Set<string>()
/** The upload of every file in flight, so a chip taken out mid-upload can be called off. */
const aborts = new Map<number, AbortController>()

/** The library Composer wired to uploads, voice and the slash menu. */

/** How many levels the recorder keeps: more than the widest composer has bars (a bar is 4px). */
const MAX_LEVELS = 400

export function Composer({
    draft,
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
    const own = useId()
    const key = draft ?? own
    const here = useRef(key)
    here.current = key
    const { setText, setFiles, setReferences, setUploading, forget } = useDrafts.getState()
    const value = useDrafts((s) => draftText(s.text, key))
    const pending = useDrafts((s) => draftFiles(s.files, key))
    const references = useDrafts((s) => draftReferences(s.references, key))
    // A file is on its way: the chips show it and Send waits for it.
    const uploading = useDrafts((s) => !!s.uploading[key])
    const setValue = useCallback((next: string | ((current: string) => string)) => setText(key, next), [setText, key])
    const setPending = useCallback((next: (current: DraftFile[]) => DraftFile[]) => setFiles(key, next), [setFiles, key])
    useEffect(() => () => forget(own), [forget, own])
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
            ...files.map((file): DraftFile =>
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
    }, [setPending])

    // The box is too small to aim at: the whole panel takes the files. The island is small itself.
    const drop = useFileDrop(box, add, bare)
    const dropZone = <DropZone look={bare ? 'overlay' : 'cover'} active={drop.over} hint="Files, images and audio" />

    /** Takes a chip out of the composer, calling off its upload when one is running. */
    const remove = (id: number) => {
        aborts.get(id)?.abort()
        aborts.delete(id)
        setPending((all) => all.filter((x) => x.id !== id))
    }

    const send = async (queue = false) => {
        // One send at a time: a second one would upload the same files again and send the message twice.
        if (sending.has(key)) return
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
        sending.add(key)
        if (hasFiles) setUploading(key, true)
        try {
            const uploads = ready.map((p) => {
                const controller = new AbortController()
                aborts.set(p.id, controller)
                return { id: p.id, file: p.file, signal: controller.signal }
            })
            // The chips say the upload is running while it does.
            setPending((all) =>
                all.map((p) => (p.state === 'ready' ? { ...p, state: 'uploading' } : p))
            )
            const outcomes = await uploadEach(uploads, (file, signal) =>
                uploadFile(file, signal)
            )
            // Taken out mid-upload: not sent, even if its upload finished anyway.
            const still = new Set(draftFiles(useDrafts.getState().files, key).map((p) => p.id))
            const uploaded: VizierAttachment[] = []
            const failed: string[] = []
            for (const outcome of outcomes) {
                if (outcome.attachment) {
                    if (still.has(outcome.id)) uploaded.push(outcome.attachment)
                } else if (outcome.reason) {
                    failed.push(outcome.reason)
                }
            }
            // The files that made it leave the composer; the ones that didn't say why.
            setPending((all) =>
                all.flatMap((p) => {
                    const outcome = outcomes.find((o) => o.id === p.id)
                    if (!outcome) return [p]
                    if (outcome.attachment) return []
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
            onSend(text, uploaded, spoken, queue, references)
            setReferences(key, draftReferences(useDrafts.getState().references, key).filter((r) => !references.includes(r)))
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
            sending.delete(key)
            setUploading(key, false)
            for (const p of ready) aborts.delete(p.id)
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

    // Another conversation: a recording isn't carried over, and a draft that stepped aside is put back.
    useEffect(
        () => () => {
            discardVoice()
            if (aside.current) setText(key, aside.current)
            aside.current = ''
        },
        [key] // eslint-disable-line react-hooks/exhaustive-deps
    )

    const sendVoice = async () => {
        // One send at a time, as with a message: a second one would upload the recording twice.
        if (sending.has(key)) return
        // Sending mid-recording stops it first and sends what was recorded.
        const blob =
            voice?.mode === 'recording' ? recorder.current?.stop() : voice?.blob
        if (!blob) return
        sending.add(key)
        setUploading(key, true)
        player.current?.pause()
        try {
            onSendAudio(
                await uploadFile(
                    new File([blob], 'voice-message.wav', { type: blob.type })
                ),
                references
            )
            setReferences(key, [])
            // Moved on meanwhile: what is recorded now belongs to another conversation.
            if (here.current === key) setVoice(null)
        } catch (e) {
            toast.error(
                "Couldn't send the voice message",
                e instanceof Error ? e.message : undefined
            )
        } finally {
            sending.delete(key)
            setUploading(key, false)
        }
    }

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
                references={
                    references.length > 0
                        ? references.map((r) => (
                              <ReferenceChip
                                  key={r.kind + referenceLabel(r)}
                                  kind={r.kind}
                                  label={referenceLabel(r)}
                                  onRemove={() => setReferences(key, references.filter((x) => x !== r))}
                              />
                          ))
                        : undefined
                }
                onDropReference={() => setReferences(key, references.slice(0, -1))}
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
