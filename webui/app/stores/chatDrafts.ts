import { create } from 'zustand'
import { read, write } from '../lib/remember'

/** A file waiting in the message box. */
export type DraftFile = {
    id: number
    file: File
    state: 'ready' | 'uploading' | 'failed'
    reason?: string
}

type DraftStore = {
    text: Record<string, string>
    files: Record<string, DraftFile[]>
    /** Conversations whose files or recording are on their way. */
    uploading: Record<string, boolean>
    setText: (key: string, next: string | ((current: string) => string)) => void
    setFiles: (key: string, next: (current: DraftFile[]) => DraftFile[]) => void
    setUploading: (key: string, on: boolean) => void
    /** The conversation is gone, or its box was only ever this page's. */
    forget: (key: string) => void
}

const PREFIX = 'vizier.chat.draft.'
const NO_FILES: DraftFile[] = []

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

const without = <T>(all: Record<string, T>, key: string) => {
    const { [key]: _gone, ...rest } = all
    return rest
}

/**
 * What is written but not sent, per conversation. It lives outside the message box, so an upload
 * that ends after the person moved on still settles the draft it belongs to. The text outlives a
 * reload; files can't be kept in browser storage and don't.
 */
export const useDrafts = create<DraftStore>()((set, get) => ({
    text: {},
    files: {},
    uploading: {},
    setText: (key, next) => {
        const value = typeof next === 'function' ? next(draftText(get().text, key)) : next
        if (kept(key)) write(key, value || undefined)
        set((s) => ({ text: { ...s.text, [key]: value } }))
    },
    setFiles: (key, next) => set((s) => ({ files: { ...s.files, [key]: next(draftFiles(s.files, key)) } })),
    setUploading: (key, on) => set((s) => ({ uploading: { ...s.uploading, [key]: on } })),
    forget: (key) => {
        if (kept(key)) write(key, undefined)
        set((s) => ({ text: without(s.text, key), files: without(s.files, key), uploading: without(s.uploading, key) }))
    },
}))
