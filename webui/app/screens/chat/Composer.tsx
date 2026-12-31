import {
    Button,
    Composer as LibraryComposer,
    DropZone,
    ReferenceChip,
    UploadRow,
    UploadTile,
    VoiceRecorder,
    focusMessageField,
    messageField,
    type ComposerCompanion,
    type ComposerRemote,
    type ComposerOpened,
    type ComposerWork,
    type MentionMenuItem,
    type SkillMenuItem,
} from '@vizier/design'
import { useCallback, useContext, useEffect, useId, useMemo, useRef, useState, type ReactNode } from 'react'
import { createPortal } from 'react-dom'
import { aborted, ApiError, isAborted } from '../../api/transport'
import { entityToken, insertEntityLink } from '../../lib/entityLinks'
import { useAction } from '../../stores/actions'
import { isEntitySuggestion, suggestionsFor, useLinkTargets, type EntitySuggestion } from '../../stores/linkTargets'
import { useAgentSkills } from './useAgentSkills'
import { useFileDrop } from '../../lib/useFileDrop'
import { useMobile } from '../../lib/useMobile'
import { useCapabilities } from '../../stores/capabilities'
import { useSession } from '../../stores/session'
import { draftFiles, draftReferences, draftText, useDrafts, type DraftFile } from '../../stores/chatDrafts'
import { toast } from '../../stores/toasts'
import { leaveBox } from '../../lib/sendMotion'
import { mentionToken, withoutMention } from '../../lib/projects'
import { referenceLabel, referenceSource, type ProjectMention, type Reference } from '../../lib/references'
import { ProjectReferencesContext } from '../shared/references'
import { fileSize, overLimit, sentOf, uploadFile } from '../../lib/upload'
import { WavRecorder } from '../../lib/wavRecorder'
import type { VizierAttachment } from '../../api/frames'
import { bytesLeft, needKey } from '../../lib/speech/places'
import { useSpeech, type Want } from '../../stores/speech'
import { opensPanel, SpeechAskPanel, SpeechAskRow } from './SpeechParts'
import type { VoiceHere } from './useAgentVoice'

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

/** What `@` offers where a project is open. Keep it stable: a new one asks again. */
export type ComposerMentions = {
    /** The best matches for what was typed; for nothing typed, what is likely. */
    search: (query: string) => Promise<ProjectMention[]>
    /** How a command ended, quietly beside it. */
    note?: (mention: ProjectMention) => string | undefined
}

type Props = {
    /** The conversation what is typed here belongs to (`draftKey`). Left out, it lasts as long as the box. */
    draft?: string
    /** The name of a box without a `draft`, for a host that reads what is in it. */
    boxId?: string
    /** A call runs beside the box: its files are stored as they come, so a sentence can take them. */
    onCall?: boolean
    agentId: string
    agentName: string
    /** How the agent listens and speaks here. Left out, it does neither. */
    agentVoice?: VoiceHere
    /** A live voice call's row, drawn above the text. */
    call?: ReactNode
    /** Starts a live voice call: Send shows the voice icon while nothing is typed. */
    onTalk?: () => void
    busy: boolean
    /** Why it can't send (the agent is down), in place of the placeholder. */
    disabledReason?: string
    /** Work stopped by a role limit or a missing collection. */
    stopped?: { message: string; action?: ReactNode }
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
    ) => boolean | void
    /** False from either: it did not go out, so it stays in the box. */
    /** `words`: what this computer heard in it, for an agent that listens here. */
    onSendAudio: (attachment: VizierAttachment, references?: Reference[], words?: string) => boolean | void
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
    /** The host's own entries for the slash menu, before the agent's. Each says where it is from. */
    skills?: SkillMenuItem[]
    mentions?: ComposerMentions
}

const NO_SKILLS: SkillMenuItem[] = []

const mentionItem = (m: ProjectMention, note?: string): MentionMenuItem => (m.kind === 'run' ? { kind: 'run', id: m.run, name: m.command, note } : { kind: m.kind, id: m.path, name: m.path, note })

let pendingId = 1

const sum = (all: DraftFile[], of: (p: DraftFile) => number) => all.reduce((n, p) => n + of(p), 0)

// These outlive the box: a send can still be uploading when the person opens another conversation.
/** Drafts with a send in flight: a second one would upload the same files and send the message twice. */
const sending = new Set<string>()
/** Drafts whose send the person called off. */
const calledOff = new Set<string>()
/** Every file of a message on its way, so one taken out, or all of them, can be called off. */
const aborts = new Map<number, AbortController>()
/** Uploads that are running, so a send joins one that a call began. */
const uploads = new Map<number, Promise<VizierAttachment | undefined>>()

/** The library Composer wired to uploads, voice and the slash menu. */

/** How many levels the recorder keeps: more than the widest composer has bars (a bar is 4px). */
const MAX_LEVELS = 400

export function Composer({
    draft,
    boxId,
    onCall = false,
    agentId,
    agentName,
    agentVoice,
    onTalk,
    call,
    busy,
    disabledReason,
    stopped,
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
    skills: hostSkills = NO_SKILLS,
    mentions,
}: Props) {
    const mobile = useMobile()
    const made = useId()
    const own = boxId ?? made
    const key = draft ?? own
    // The conversation on screen; none once the box is gone.
    const here = useRef('')
    useEffect(() => {
        here.current = key
        return () => {
            here.current = ''
        }
    }, [key])
    const { setText, setFiles, setReferences, setUploading, setHeld, forget } = useDrafts.getState()
    const value = useDrafts((s) => draftText(s.text, key))
    const pending = useDrafts((s) => draftFiles(s.files, key))
    const references = useDrafts((s) => draftReferences(s.references, key))
    // A file is on its way: its tile shows it and Send waits for it.
    const uploading = useDrafts((s) => !!s.uploading[key])
    // A file didn't arrive, so the message was not sent.
    const held = useDrafts((s) => !!s.held[key])
    const maxUploadBytes = useCapabilities((s) => s.maxUploadBytes)
    const setValue = useCallback((next: string | ((current: string) => string)) => setText(key, next), [setText, key])
    const setPending = useCallback((next: (current: DraftFile[]) => DraftFile[]) => setFiles(key, next), [setFiles, key])
    const patch = (id: number, change: Partial<DraftFile>) =>
        setPending((all) => all.map((p) => (p.id === id ? { ...p, ...change } : p)))
    useEffect(() => () => forget(own), [forget, own])
    const [voice, setVoice] = useState<{
        mode: 'recording' | 'recorded'
        elapsed: number
        blob?: Blob
        /** Turned into words on this computer before it is sent. */
        hearing?: 'busy' | 'failed' | 'nothing'
        words?: string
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

    // `@`: asked as the person types, a moment behind the keys.
    const [mentioned, setMentioned] = useState<ProjectMention[] | null>(null)
    const mentionQuery = mentions && dismissedAt !== value ? mentionToken(value)?.query : undefined
    useEffect(() => {
        if (!mentions || mentionQuery === undefined) return setMentioned(null)
        let alive = true
        const timer = setTimeout(() => void mentions.search(mentionQuery).then((found) => alive && setMentioned(found), () => alive && setMentioned([])), 80)
        return () => {
            alive = false
            clearTimeout(timer)
        }
    }, [mentions, mentionQuery])

    // It stands above the text as a chip, so the token it was typed as goes.
    const pickMention = (item: MentionMenuItem) => {
        const found = mentioned?.find((m) => m.kind === item.kind && 'id' in item && (m.kind === 'run' ? m.run : m.path) === item.id)
        if (!found) return
        useDrafts.getState().refer(key, found)
        setValue(withoutMention)
        setMentioned(null)
    }
    const project = useContext(ProjectReferencesContext)

    // Whether each half works in this window, or will once its model is downloaded.
    const { hears = 'off', speaks = 'off', hearing, voice: speaking } = agentVoice ?? {}
    const micHere = hears !== 'off' && hears !== 'elsewhere'
    const spokenHere = speaks !== 'off' && speaks !== 'elsewhere'
    const speechAsk = useSpeech((s) => s.asks[agentId])
    /**
     * Whether the models are here for what the person is about to do. A call or a recording needs
     * only the listening one, but asks for both at once; a voice alone never holds it up.
     */
    const readyFor = async (want: Want): Promise<boolean> => {
        const { ask, statuses } = useSpeech.getState()
        if (want === 'replies') return ask(agentId, want, speaking ? [speaking] : [])
        if (hears === 'server') return true
        if (hears === 'ready') {
            // Only the voice's own small file is missing: it comes meanwhile, unasked.
            const status = speaking && statuses[needKey(speaking)]
            if (status && status.done > 0 && bytesLeft([status]) > 0) void ask(agentId, 'voice', [speaking])
            return true
        }
        return ask(agentId, want, [hearing, speaking].filter((need) => !!need))
    }

    // A spoken reply needs the agent's Text-to-Speech; without it there is no switch to keep on.
    useEffect(() => {
        if (!spokenHere) setSpoken(false)
    }, [spokenHere])
    const input = useRef<HTMLInputElement>(null)
    const recorder = useRef<WavRecorder | null>(null)
    const timer = useRef<ReturnType<typeof setInterval> | null>(null)
    /** The recording being sent. Discarding it takes it back, wherever its sending has got to. */
    const sendingBlob = useRef<Blob | null>(null)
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

    const agentSkills = useAgentSkills(agentId)
    // Where the host has skills of its own, one of the agent's can share a name with one of them.
    const skills = useMemo(
        () => [...BUILTIN, ...hostSkills, ...(hostSkills.length ? agentSkills.map((s) => ({ ...s, source: 'agent' })) : agentSkills)],
        [agentSkills, hostSkills]
    )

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
        requestAnimationFrame(() => focusMessageField(box.current, 'end'))
    }
    const typing = !disabledReason && !stopped && !voice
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
            setPending((all) => [
                ...all,
                ...added.map((file): DraftFile => {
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
        [maxUploadBytes, setPending]
    )

    // The box is too small to aim at: the whole panel takes the files. The island is small itself.
    const drop = useFileDrop(box, add, bare)
    const mayImport = useSession((s) => !bare && s.can('agents:create'))
    const dropZone = <DropZone look={bare ? 'overlay' : 'cover'} active={drop.over} hint={mayImport ? 'Files, images and audio. An agent’s file is imported.' : 'Files, images and audio'} />

    /** Takes a file out of the message, calling off its upload when one is running. */
    const remove = (p: DraftFile) => {
        aborts.get(p.id)?.abort()
        if (p.picture) URL.revokeObjectURL(p.picture)
        setPending((all) => all.filter((x) => x.id !== p.id))
    }

    const notSent = () => toast.error('Not sent: this chat is still connecting', 'Your message is still in the box. Try again in a moment.')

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
        // A refused file is not part of the message, and never holds it back.
        const batch = pending.filter((p) => !p.refused).map((p) => ({ ...p, stop: aborts.get(p.id) ?? new AbortController() }))
        if (!text && batch.length === 0) return
        sending.add(key)
        calledOff.delete(key)
        setHeld(key, false)
        try {
            for (const p of batch) aborts.set(p.id, p.stop)
            // A message of its own goes out at once; only files take a moment.
            if (batch.length > 0) setUploading(key, true)
            // One that is stored already is not sent again.
            const outcomes = batch.length > 0 ? await Promise.all(batch.map(async (p) => p.attachment ?? (await upload(p, p.stop)))) : []
            // Called off: the text and the files are as they were.
            if (calledOff.has(key)) return
            // What is left of the message: a file taken out meanwhile doesn't go with it.
            const left = outcomes.filter((_, i) => !batch[i].stop.signal.aborted)
            const attachments = left.filter((a) => a !== undefined)
            if (attachments.length < left.length) {
                setHeld(key, true)
                // Its box says so; from anywhere else it would go unnoticed.
                if (here.current !== key) toast.error('Message not sent', "A file didn't upload.")
                return
            }
            if (!text && attachments.length === 0) return
            // Only where the message is drawn above this box: Home leads to another page.
            if (draft && here.current === key) leaveBox(text, messageField(box.current))
            // The files stay as stored, so trying again doesn't upload them again.
            if (onSend(text, attachments, spoken, queue, references) === false) return notSent()
            for (const p of batch) if (p.picture) URL.revokeObjectURL(p.picture)
            setPending((all) => all.filter((p) => !batch.some((b) => b.id === p.id)))
            setReferences(key, draftReferences(useDrafts.getState().references, key).filter((r) => !references.includes(r)))
            // Only the text that was sent is cleared: what was typed meanwhile stays.
            const stepped = here.current === key ? aside.current : ''
            if (here.current === key) aside.current = ''
            setValue((current) => (current === typed ? stepped : current))
        } finally {
            sending.delete(key)
            calledOff.delete(key)
            setUploading(key, false)
            for (const p of batch) aborts.delete(p.id)
        }
    }

    /** Uploads one file and says on its tile how that goes: where it is stored, or nothing. It never throws. */
    const upload = (p: DraftFile, stop: AbortController): Promise<VizierAttachment | undefined> => {
        const running = uploads.get(p.id)
        if (running) return running
        const mine = store(p, stop).finally(() => uploads.delete(p.id))
        uploads.set(p.id, mine)
        return mine
    }

    const store = async (p: DraftFile, stop: AbortController): Promise<VizierAttachment | undefined> => {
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
            return attachment
        } catch (e) {
            patch(p.id, isAborted(e) || stop.signal.aborted ? { state: 'ready', sent: 0 } : { state: 'failed', sent: 0, reason: failure(e) })
        }
    }

    // One that failed waits for the person: Send tries it again.
    const unstored = onCall ? pending.filter((p) => p.state === 'ready' && !p.refused && !p.attachment) : []
    useEffect(() => {
        for (const p of unstored) {
            if (uploads.has(p.id)) continue
            const stop = new AbortController()
            aborts.set(p.id, stop)
            void upload(p, stop).finally(() => aborts.get(p.id) === stop && !sending.has(key) && aborts.delete(p.id))
        }
    }, [unstored.map((p) => p.id).join()]) // eslint-disable-line react-hooks/exhaustive-deps

    /** Calls every upload of the message off. What is stored already stays so. */
    const cancel = () => {
        calledOff.add(key)
        for (const p of pending) aborts.get(p.id)?.abort()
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
        sendingBlob.current = null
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

    /** What is said in a recording, heard on this computer. Nothing when it can't be sent. */
    const hear = async (blob: Blob): Promise<string | undefined> => {
        const put = (change: { hearing?: 'busy' | 'failed' | 'nothing'; words?: string }) =>
            here.current === key && sendingBlob.current === blob && setVoice((v) => (v ? { ...v, mode: 'recorded', blob, hearing: undefined, ...change } : v))
        const listen = agentVoice?.device().hears
        if (!listen) {
            put({ hearing: 'failed' })
            return
        }
        put({ hearing: 'busy' })
        try {
            const words = (await listen(blob)).trim()
            put(words ? { words } : { hearing: 'nothing' })
            return words || undefined
        } catch {
            put({ hearing: 'failed' })
        }
    }

    const recordAgain = () => {
        discardVoice()
        void startRecording()
    }

    const sendVoice = async () => {
        // One send at a time, as with a message: a second one would upload the recording twice.
        if (sending.has(key)) return
        // Sending mid-recording stops it first and sends what was recorded.
        const blob =
            voice?.mode === 'recording' ? recorder.current?.stop() : voice?.blob
        if (!blob) return
        // Read before anything is waited for: the box may be another conversation's afterwards.
        const heard = voice?.words
        sendingBlob.current = blob
        sending.add(key)
        setUploading(key, true)
        player.current?.pause()
        try {
            const words = hears === 'server' ? undefined : (heard ?? (await hear(blob)))
            if (hears !== 'server' && !words) return
            // Discarded, or left, while it was listened to.
            if (words && (here.current !== key || sendingBlob.current !== blob)) return
            const recording = await uploadFile(new File([blob], 'voice-message.wav', { type: blob.type }))
            if (onSendAudio(recording, references, words) === false) return notSent()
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

    const going = pending.filter((p) => !p.refused)
    // Taking out what failed lets the message go.
    const waiting = held && going.some((p) => p.state === 'failed')

    const askPanel = opensPanel(speechAsk)
    const askRow = agentVoice && speechAsk && !askPanel && <SpeechAskRow agentId={agentId} ask={speechAsk} onCall={onTalk} onRecord={voice ? undefined : () => void startRecording()} />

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
                          : mentioned && mentionQuery !== undefined
                            ? {
                                  label: 'Files, folders and commands',
                                  query: mentionQuery,
                                  items: mentioned.map((m) => mentionItem(m, mentions?.note?.(m))),
                                  onPick: pickMention,
                                  onDismiss: () => setDismissedAt(value),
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
                opened={
                    askPanel && speechAsk
                        ? {
                              content: <SpeechAskPanel agentId={agentId} agentName={agentName} ask={speechAsk} bare={bare} />,
                              onClose: () => useSpeech.getState().dismiss(agentId),
                          }
                        : opened
                }
                phone={mobile}
                onStop={onStop}
                disabledReason={disabledReason}
                stopped={stopped}
                placeholder={placeholder}
                skills={skills}
                mic={micHere}
                appOnly={
                    hears === 'elsewhere' || speaks === 'elsewhere'
                        ? { mic: hears === 'elsewhere', spoken: speaks === 'elsewhere', talk: hears === 'elsewhere' }
                        : undefined
                }
                recording={voice?.mode === 'recording'}
                onAttach={() => input.current?.click()}
                onMic={() =>
                    voice
                        ? recorder.current?.state === 'recording' &&
                          recorder.current.stop()
                        : void readyFor('record').then((ready) => void (ready && here.current === key && startRecording()))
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
                            note={
                                voice.hearing === 'busy' ? (
                                    'Transcribing…'
                                ) : voice.hearing === 'nothing' ? (
                                    'No speech heard. Nothing was sent.'
                                ) : voice.hearing === 'failed' ? (
                                    <>
                                        <span className="text-failed-text">Couldn’t transcribe this.</span> Your recording is still here.
                                    </>
                                ) : undefined
                            }
                            action={
                                voice.hearing === 'nothing' ? (
                                    <Button size="sm" onClick={recordAgain}>
                                        Record again
                                    </Button>
                                ) : voice.hearing === 'failed' ? (
                                    <Button size="sm" onClick={() => void sendVoice()}>
                                        Try again
                                    </Button>
                                ) : undefined
                            }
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
                spoken={
                    spokenHere
                        ? {
                              on: spoken,
                              onChange: (on) => (on && speaks !== 'server' ? void readyFor('replies').then((ready) => here.current === key && setSpoken(ready)) : setSpoken(on)),
                          }
                        : undefined
                }
                onTalk={onTalk && (() => void readyFor('call').then((ready) => ready && here.current === key && onTalk()))}
                call={
                    call || askRow ? (
                        <div className="flex flex-col gap-10">
                            {askRow}
                            {call}
                        </div>
                    ) : undefined
                }
                references={
                    references.length > 0
                        ? references.map((r) => (
                              <ReferenceChip
                                  key={r.kind + (referenceSource(r) ?? '') + referenceLabel(r)}
                                  kind={r.kind}
                                  source={referenceSource(r)}
                                  gone={project?.gone(r)}
                                  label={referenceLabel(r)}
                                  onRemove={() => setReferences(key, references.filter((x) => x !== r))}
                              />
                          ))
                        : undefined
                }
                onDropReference={() => setReferences(key, references.slice(0, -1))}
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
