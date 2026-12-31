/** Something of the open project named with `@`: a file, a folder, or a command that ran. */
export type ProjectMention = { kind: 'path' | 'folder'; path: string } | { kind: 'run'; run: string; command: string }

/**
 * What a message is about: words from the conversation, or one of its files; in a project, words from
 * one of its files or from a page, and what the message mentions.
 */
export type Reference =
    | { kind: 'quote'; text: string; uid?: string }
    | { kind: 'file'; name: string }
    | { kind: 'artifact'; path: string; lines?: [number, number]; text: string }
    | { kind: 'page'; page: string; text: string }
    | ProjectMention

/** A quote points at a message the agent already has: past this it only repeats it. */
export const MAX_QUOTE = 600

/** Words from a project's file are not in the conversation, so more of them is worth carrying. */
export const MAX_ARTIFACT_QUOTE = 4000

export function referenceLabel(r: Reference): string {
    switch (r.kind) {
        case 'file':
            return r.name
        case 'path':
        case 'folder':
            return r.path
        case 'run':
            return r.command
        default:
            return r.text
    }
}

const baseName = (path: string) => path.slice(path.lastIndexOf('/') + 1)

/** Where quoted words are from, when that is not the conversation: "stream.rs:12–14", or a page's address. */
export function referenceSource(r: Reference): string | undefined {
    if (r.kind === 'page') return r.page.replace(/^https?:\/\//, '')
    if (r.kind !== 'artifact') return undefined
    if (!r.lines) return baseName(r.path)
    const [from, to] = r.lines
    return `${baseName(r.path)}:${from === to ? from : `${from}–${to}`}`
}

const identity = (r: Reference) => JSON.stringify([r.kind, referenceLabel(r), r.kind === 'artifact' ? [r.path, r.lines] : r.kind === 'page' ? r.page : r.kind === 'run' ? r.run : null])

export const sameReference = (a: Reference, b: Reference) => identity(a) === identity(b)

/** Words to quote, on one line and no longer than a quote may be. `uid`: the message they are from. */
export function quote(text: string, uid?: string): Reference | null {
    const line = text.replace(/\s+/g, ' ').trim()
    if (!line) return null
    const cut = line.length > MAX_QUOTE ? `${line.slice(0, MAX_QUOTE).trimEnd()}…` : line
    // A message drawn before it was stored goes by a name of this page's own, which no later read knows.
    return { kind: 'quote', text: cut, ...(uid && !uid.startsWith('live-') ? { uid } : {}) }
}

/** Words selected in a project's file or a page, with their line breaks: code is not prose. */
export function artifactText(selected: string): string | null {
    const text = selected.replace(/\r\n/g, '\n').replace(/^\n+|\s+$/g, '')
    if (!text.trim()) return null
    return text.length > MAX_ARTIFACT_QUOTE ? `${text.slice(0, MAX_ARTIFACT_QUOTE).trimEnd()}…` : text
}

const lineAt = (node: Node, last: boolean): number | undefined => {
    const el = node instanceof Element ? node : node.parentElement
    const found = el?.closest<HTMLElement>('[data-line]') ?? (last ? Array.from(el?.querySelectorAll<HTMLElement>('[data-line]') ?? []).at(-1) : el?.querySelector<HTMLElement>('[data-line]'))
    const no = Number(found?.dataset.line)
    return no > 0 ? no : undefined
}

/** The lines (`data-line`) a selection covers; nothing where the text is not drawn by lines. */
export function linesOf(range: Range): [number, number] | undefined {
    const from = lineAt(range.startContainer, false)
    const to = lineAt(range.endContainer, true) ?? from
    return from && to ? [Math.min(from, to), Math.max(from, to)] : undefined
}

type Wire = { quote?: unknown; message?: unknown; file?: unknown; path?: unknown; lines?: unknown; page?: unknown }

function repliedTo(r: Reference): object | null {
    switch (r.kind) {
        case 'quote':
            return { quote: r.text, ...(r.uid ? { message: r.uid } : {}) }
        case 'file':
            return { file: r.name }
        case 'artifact':
            return { path: r.path, ...(r.lines ? { lines: r.lines } : {}), quote: r.text }
        case 'page':
            return { page: r.page, quote: r.text }
        default:
            return null
    }
}

/** A folder ends in "/", so what it is needs no field of its own. */
function mentioned(r: Reference): object | null {
    if (r.kind === 'path') return { path: r.path }
    if (r.kind === 'folder') return { path: `${r.path.replace(/\/+$/, '')}/` }
    return r.kind === 'run' ? { run: r.run, command: r.command } : null
}

/** As a request carries them. The agent is shown a request's metadata, so the words speak for themselves. */
export function referenceMetadata(list: Reference[] | undefined) {
    const replying_to = (list ?? []).map(repliedTo).filter((r) => r !== null)
    const mentions = (list ?? []).map(mentioned).filter((r) => r !== null)
    if (!replying_to.length && !mentions.length) return null
    return { ...(replying_to.length ? { replying_to } : {}), ...(mentions.length ? { mentions } : {}) }
}

const pair = (v: unknown): [number, number] | undefined => (Array.isArray(v) && v.length === 2 && v.every((n) => typeof n === 'number') ? [v[0], v[1]] : undefined)

/** What a stored request was about. Anything else in its metadata is not this page's to read. */
export function referencesOf(metadata: unknown): Reference[] {
    const { replying_to, mentions } = (metadata ?? {}) as { replying_to?: unknown; mentions?: unknown }
    const quotes = (Array.isArray(replying_to) ? replying_to : []).flatMap((r: Wire | null): Reference[] => {
        if (typeof r?.quote === 'string') {
            const lines = pair(r.lines)
            if (typeof r.path === 'string') return [{ kind: 'artifact', path: r.path, ...(lines ? { lines } : {}), text: r.quote }]
            if (typeof r.page === 'string') return [{ kind: 'page', page: r.page, text: r.quote }]
            return [{ kind: 'quote', text: r.quote, ...(typeof r.message === 'string' ? { uid: r.message } : {}) }]
        }
        return typeof r?.file === 'string' ? [{ kind: 'file', name: r.file }] : []
    })
    const named = (Array.isArray(mentions) ? mentions : []).flatMap((m: { path?: unknown; run?: unknown; command?: unknown } | null): Reference[] => {
        if (typeof m?.path === 'string') return [m.path.endsWith('/') ? { kind: 'folder', path: m.path.slice(0, -1) } : { kind: 'path', path: m.path }]
        return typeof m?.run === 'string' ? [{ kind: 'run', run: m.run, command: typeof m.command === 'string' ? m.command : 'A command' }] : []
    })
    return [...quotes, ...named]
}

const WORD = /[\p{L}\p{N}_’'-]/u

/** The selected text, grown to whole words at both ends: a drag rarely starts on one. */
export function wholeWords(range: Range): string {
    const r = range.cloneRange()
    const { startContainer, endContainer } = r
    if (startContainer.nodeType === Node.TEXT_NODE) {
        const text = startContainer.textContent ?? ''
        let i = r.startOffset
        while (i > 0 && WORD.test(text[i] ?? '') && WORD.test(text[i - 1])) i -= 1
        r.setStart(startContainer, i)
    }
    if (endContainer.nodeType === Node.TEXT_NODE) {
        const text = endContainer.textContent ?? ''
        let i = r.endOffset
        while (i > 0 && i < text.length && WORD.test(text[i - 1]) && WORD.test(text[i])) i += 1
        r.setEnd(endContainer, i)
    }
    return prose(r.cloneContents())
}

const BLOCKS = 'p, li, h1, h2, h3, h4, h5, h6, pre, blockquote, div, tr, td, th, br, hr'

/** Drawn text as it reads: blocks apart from one another, and nothing that is only a control. */
export function prose(node: Node): string {
    if (node.nodeType === Node.TEXT_NODE) return node.textContent ?? ''
    // Maths is drawn twice, once for screen readers.
    if (node instanceof Element && node.matches('button, svg, .katex-mathml')) return ''
    const inside = Array.from(node.childNodes, prose).join('')
    return node instanceof Element && node.matches(BLOCKS) ? ` ${inside} ` : inside
}
