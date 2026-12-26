/** What a message is about: words from the conversation, or one of its files. */
export type Reference = { kind: 'quote'; text: string; uid?: string } | { kind: 'file'; name: string }

/** A quote points at a message the agent already has: past this it only repeats it. */
export const MAX_QUOTE = 600

export const referenceLabel = (r: Reference) => (r.kind === 'quote' ? r.text : r.name)

export const sameReference = (a: Reference, b: Reference) => a.kind === b.kind && referenceLabel(a) === referenceLabel(b)

/** Words to quote, on one line and no longer than a quote may be. `uid`: the message they are from. */
export function quote(text: string, uid?: string): Reference | null {
    const line = text.replace(/\s+/g, ' ').trim()
    if (!line) return null
    const cut = line.length > MAX_QUOTE ? `${line.slice(0, MAX_QUOTE).trimEnd()}…` : line
    // A message drawn before it was stored goes by a name of this page's own, which no later read knows.
    return { kind: 'quote', text: cut, ...(uid && !uid.startsWith('live-') ? { uid } : {}) }
}

/** As a request carries them. The agent is shown a request's metadata, so the words speak for themselves. */
export const referenceMetadata = (list: Reference[] | undefined) =>
    list?.length ? { replying_to: list.map((r) => (r.kind === 'quote' ? { quote: r.text, ...(r.uid ? { message: r.uid } : {}) } : { file: r.name })) } : null

/** What a stored request was about. Anything else in its metadata is not this page's to read. */
export function referencesOf(metadata: unknown): Reference[] {
    const list = (metadata as { replying_to?: unknown } | null | undefined)?.replying_to
    if (!Array.isArray(list)) return []
    return list.flatMap((r: { quote?: unknown; message?: unknown; file?: unknown } | null): Reference[] => {
        if (typeof r?.quote === 'string') return [{ kind: 'quote', text: r.quote, ...(typeof r.message === 'string' ? { uid: r.message } : {}) }]
        return typeof r?.file === 'string' ? [{ kind: 'file', name: r.file }] : []
    })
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
