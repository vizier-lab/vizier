import {
    Attachment,
    Composer as LibraryComposer,
    DropZone,
    FilterTabs,
    Icon,
    Tooltip,
    VoiceRecorder,
    type MentionMenuItem,
    type SkillMenuItem,
} from '@vizier/design'
import { useCallback, useEffect, useRef, useState, type ReactNode } from 'react'
import { api } from '../../api/client'
import {
    listProjectSkills,
    suggestProjectFiles,
    type FileSuggestion,
    type ProjectMode,
    type ProjectSkill,
} from '../../api/endpoints/projects'
import { entityToken, insertEntityLink } from '../../lib/entityLinks'
import { insertMention, mentionQuery, pickedMentions } from '../../lib/mentions'
import { isEntitySuggestion, suggestionsFor, useLinkTargets, type EntitySuggestion } from '../../stores/linkTargets'
import { skillDescription } from '../../lib/skillDescription'
import { abbreviate } from '../../lib/format'
import { useMobile } from '../../lib/useMobile'
import { toast } from '../../stores/toasts'
import { fileSize, MAX_UPLOAD_BYTES, uploadEach, uploadFile } from '../../lib/upload'
import { WavRecorder } from '../../lib/wavRecorder'
import type { VizierAttachment } from '../../api/frames'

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
    /** Starts a live voice call (spec 055): Send shows the voice icon while nothing is typed. */
    /** A live voice call's row, drawn above the text (spec 055). */
    call?: ReactNode
    onTalk?: () => void
    busy: boolean
    /** Why it can't send (the agent is down), in place of the placeholder. */
    disabledReason?: string
    /** The placeholder, in place of "Message <agent> …". */
    placeholder?: string
    context: { used: number; window: number; detail?: string } | null
    onSend: (
        text: string,
        attachments: VizierAttachment[],
        spoken: boolean,
        mentions?: string[],
        /** Run it as a new turn after the one in progress (Ctrl/Cmd+Enter while busy, spec 062). */
        queue?: boolean
    ) => void
    onSendAudio: (attachment: VizierAttachment) => void
    onCommand: (command: 'abort' | 'checkpoint' | 'lobotomy') => void
    onStop: () => void
    /** `/btw <question>`: opens the side chat window, which asks `question` at once. */
    onSideChat?: (question: string) => void
    /** The project chat this composer is in (spec 041): its saved mode and id. */
    project?: { id: string; mode: ProjectMode; shell?: boolean }
    onModeChange?: (mode: ProjectMode) => void
    topicId?: string
    /** In front of the status strip's back panel: a solid box casting its shadow up onto it. */
    lifted?: boolean
}

let pendingId = 1

/** The library Composer wired to uploads, voice, the slash menu and the context ring. */

/** Under the composer while the agent works (spec 062 contracts/webui.md W1): what Enter does now,
 * and the shortcut that keeps the old behaviour. Never on a phone, which has no shortcut. */
function BusyHint() {
    const mac = typeof navigator !== 'undefined' && /Mac|iPhone|iPad/.test(navigator.platform || navigator.userAgent)
    return <>Enter adds to the current turn · {mac ? '⌘↵' : 'Ctrl+Enter'} queues it</>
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
    context,
    onSend,
    onSendAudio,
    onCommand,
    onStop,
    onSideChat,
    project,
    onModeChange,
    topicId,
    lifted,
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
    // Plan/Build belongs to the chat, not to the composer's text; a switch applies next turn.
    const [mode, setMode] = useState<ProjectMode>(project?.mode ?? 'plan')
    useEffect(() => setMode(project?.mode ?? 'plan'), [project?.mode])
    const [picked, setPicked] = useState<string[]>([])
    const [suggestions, setSuggestions] = useState<{ at: number; items: FileSuggestion[] } | null>(null)
    const [linkSuggestions, setLinkSuggestions] = useState<EntitySuggestion[] | null>(null)
    // Escape puts the menu away until the text changes.
    const [dismissedAt, setDismissedAt] = useState<string | null>(null)
    const suggestionRequest = useRef(0)
    const linkIndex = useLinkTargets((s) => s.byAgent[agentId])
    const refreshLinks = useLinkTargets((s) => s.refresh)
    const searchLinks = useLinkTargets((s) => s.search)

    // `@` suggestions, debounced 120 ms. A stale response is dropped by request id.
    useEffect(() => {
        const token = mentionQuery(value)
        if (!project || !token) {
            setSuggestions(null)
            return
        }
        const id = ++suggestionRequest.current
        const timer = setTimeout(() => {
            suggestProjectFiles(agentId, project.id, token.query, topicId)
                .then((items) => {
                    if (suggestionRequest.current === id)
                        setSuggestions({ at: token.start, items: items ?? [] })
                })
                .catch(() => {
                    if (suggestionRequest.current === id) setSuggestions(null)
                })
        }, 120)
        return () => clearTimeout(timer)
    }, [value, project, agentId, topicId])

    // `[[` suggestions (specs/066): the cached index filtered as the person types, refreshed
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

    const pick = (path: string) => {
        const token = mentionQuery(value)
        if (!token) return
        setValue(insertMention(value, token.start, path))
        setPicked((all) => (all.includes(path) ? all : [...all, path]))
        setSuggestions(null)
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

    useEffect(() => {
        let alive = true
        // A project chat also offers the skills its own folder carries (spec 041 FR-035), read from
        // the worktree when the chat is bound to one — so the menu follows the branch. The project
        // copy wins a slug, exactly as `use_skill` resolves it.
        const mine = api.get<{ name: string; description: string }[]>(
            `/agents/${agentId}/skills`
        )
        const global = api.get<{ name: string; description: string }[]>('/skills')
        const projectSkills = project
            ? listProjectSkills(agentId, project.id, topicId)
            : Promise.resolve([] as ProjectSkill[])
        Promise.allSettled([mine, global, projectSkills]).then(
            ([mineRes, globalRes, projectRes]) => {
                if (!alive) return
                const list = [
                    ...(projectRes.status === 'fulfilled'
                        ? (projectRes.value ?? []).filter((s) => s.user_invocable)
                        : []),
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
    }, [agentId, project?.id, topicId])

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
            setValue('')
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
            setValue('')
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
            onSend(text, uploaded, spoken, pickedMentions(text, picked), queue)
            // Only the text that was sent is cleared: what was typed meanwhile stays.
            setValue((current) => (current === typed ? '' : current))
            setPicked([])
            setSuggestions(null)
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

    // A phone's tool row is only ~310px: the mode switch and the token count do not both fit
    // there at full size, and the switch is the one that changes what the next message does.
    const tokens = mobile && project ? undefined : context

    return (
        <div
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
                lifted={lifted}
                agentName={agentName}
                suggest={
                    dismissedAt === value
                        ? null
                        : suggestions
                          ? {
                                label: 'Files',
                                query: mentionQuery(value)?.query ?? '',
                                items: suggestions.items,
                                onPick: (item) => 'path' in item && pick(item.path),
                                onDismiss: () => setDismissedAt(value),
                            }
                          : linkSuggestions
                          ? {
                                label: 'Links',
                                query: entityToken(value)?.query ?? '',
                                items: linkSuggestions,
                                onPick: (item: MentionMenuItem) => {
                                    if (isEntitySuggestion(item)) pickEntity(item)
                                },
                                onDismiss: () => setDismissedAt(value),
                                emptyText: 'Nothing matches. Enter sends it as text.',
                                footer: '↑↓ to move · Tab or Enter to insert · Esc to close',
                            }
                          : null
                }
                value={value}
                onValueChange={setValue}
                onSend={(options) =>
                    void (voice ? sendVoice() : send(options?.queue))
                }
                busy={busy}
                uploading={uploading}
                hint={
                    uploading ? (
                        'Uploading…'
                    ) : busy && !mobile && !voice ? (
                        <BusyHint />
                    ) : undefined
                }
                onStop={onStop}
                disabledReason={disabledReason}
                placeholder={placeholder}
                skills={skills}
                context={tokens ?? undefined}
                tokenText={
                    mobile && tokens
                        ? `${abbreviate(tokens.used)} / ${abbreviate(tokens.window)}`
                        : undefined
                }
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
                beforeSend={
                    project && (
                        <FilterTabs<ProjectMode>
                            aria-label="Plan or Build"
                            value={mode}
                            onChange={() => {
                                // Either half toggles: pressing the active one flips to the other.
                                const next: ProjectMode = mode === 'plan' ? 'build' : 'plan'
                                setMode(next)
                                onModeChange?.(next)
                            }}
                            options={[
                                { value: 'plan', label: 'Plan', tone: 'solid' },
                                { value: 'build', label: 'Build', tone: 'live' },
                            ]}
                        />
                    )
                }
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
