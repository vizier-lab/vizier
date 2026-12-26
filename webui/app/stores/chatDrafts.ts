import type { UploadTileState } from '@vizier/design'
import { create } from 'zustand'
import type { VizierAttachment } from '../api/frames'
import { sameReference, type Reference } from '../lib/references'
import { read, write } from '../lib/remember'

/** A file waiting in the message box. */
export type DraftFile = {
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
    /** The picture itself, for its tile: an object URL, let go with the file. */
    picture?: string
}

type DraftStore = {
    text: Record<string, string>
    files: Record<string, DraftFile[]>
    references: Record<string, Reference[]>
    /** Conversations whose files or recording are on their way. */
    uploading: Record<string, boolean>
    /** Conversations whose message was not sent because a file didn't arrive. */
    held: Record<string, boolean>
    setText: (key: string, next: string | ((current: string) => string)) => void
    setFiles: (key: string, next: (current: DraftFile[]) => DraftFile[]) => void
    setReferences: (key: string, next: Reference[]) => void
    /** Adds what the message is about; the same thing twice is once. */
    refer: (key: string, reference: Reference) => void
    setUploading: (key: string, on: boolean) => void
    setHeld: (key: string, on: boolean) => void
    /** The conversation is gone, or its box was only ever this page's. */
    forget: (key: string) => void
}

const PREFIX = 'vizier.chat.draft.'
const NO_FILES: DraftFile[] = []
const NO_REFERENCES: Reference[] = []
const referencesKey = (key: string) => `${key}.references`

/** Names the draft of one person's conversation; kept in this browser across reloads. */
export const draftKey = (userId: string, agentId: string, channel: string, topicId: string) =>
    PREFIX + [userId, agentId, channel, topicId].map(encodeURIComponent).join('.')

const kept = (key: string) => key.startsWith(PREFIX)

/** What was typed there: what this page holds, else what the browser kept. */
export function draftText(text: Record<string, string>, key: string): string {
    const held = text[key]
    if (held !== undefined) return held
    const stored = kept(key) ? read<unknown>(key, '') : ''
    return typeof stored === 'string' ? stored : ''
}

export const draftFiles = (files: Record<string, DraftFile[]>, key: string) => files[key] ?? NO_FILES

// One array per stored value: a selector that hands back a new one each time never settles.
const readBack = new Map<string, Reference[]>()

export function draftReferences(references: Record<string, Reference[]>, key: string): Reference[] {
    const held = references[key]
    if (held) return held
    if (!kept(key)) return NO_REFERENCES
    if (!readBack.has(key)) {
        const stored = read<unknown>(referencesKey(key), null)
        readBack.set(key, Array.isArray(stored) ? (stored as Reference[]) : NO_REFERENCES)
    }
    return readBack.get(key)!
}

const without = <T>(all: Record<string, T>, key: string) => {
    const { [key]: _gone, ...rest } = all
    return rest
}

/**
 * What is written but not sent, per conversation. It lives outside the message box, so an upload
 * that ends after the person moved on still settles the draft it belongs to. The text and what it is
 * about outlive a reload; files can't be kept in browser storage and don't.
 */
export const useDrafts = create<DraftStore>()((set, get) => ({
    text: {},
    files: {},
    references: {},
    uploading: {},
    held: {},
    setText: (key, next) => {
        const value = typeof next === 'function' ? next(draftText(get().text, key)) : next
        if (kept(key)) write(key, value || undefined)
        set((s) => ({ text: { ...s.text, [key]: value } }))
    },
    setFiles: (key, next) => set((s) => ({ files: { ...s.files, [key]: next(draftFiles(s.files, key)) } })),
    setReferences: (key, next) => {
        readBack.delete(key)
        if (kept(key)) write(referencesKey(key), next.length ? next : undefined)
        set((s) => ({ references: { ...s.references, [key]: next } }))
    },
    refer: (key, reference) => {
        const held = draftReferences(get().references, key)
        if (!held.some((r) => sameReference(r, reference))) get().setReferences(key, [...held, reference])
    },
    setUploading: (key, on) => set((s) => ({ uploading: { ...s.uploading, [key]: on } })),
    setHeld: (key, on) => set((s) => ({ held: { ...s.held, [key]: on } })),
    forget: (key) => {
        if (kept(key)) {
            write(key, undefined)
            write(referencesKey(key), undefined)
            readBack.delete(key)
        }
        for (const f of draftFiles(get().files, key)) if (f.picture) URL.revokeObjectURL(f.picture)
        set((s) => ({
            text: without(s.text, key),
            files: without(s.files, key),
            references: without(s.references, key),
            uploading: without(s.uploading, key),
            held: without(s.held, key),
        }))
    },
}))
