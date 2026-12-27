/** A reply cut into what a voice says, as the server cuts it for a call (`live_voice/segmenter.rs`). */

const MAX_CHARS = 400
/** The first piece is short, so the voice starts soon. */
const FIRST_CHARS = 40
/** Said once in place of code, tables and addresses. */
export const NOTICE = 'The details are on your screen.'

const isUrl = (word: string) => /^www\./i.test(word) || word.includes('://')
const isTableRow = (line: string) => line.startsWith('|') || line.split('|').length > 2
const clean = (word: string) => word.replace(/[`*_#>]/g, '')

export function segments(text: string): string[] {
    let skipped = false
    let fenced = false
    const prose = text.split('\n').filter((line) => {
        const trimmed = line.trimStart()
        const fence = /^(```|~~~)/.test(trimmed)
        if (fence) fenced = !fenced
        const drop = fence || fenced || isTableRow(trimmed)
        skipped ||= drop
        return !drop
    })

    const parts: string[] = []
    let current = ''
    for (const raw of prose.join('\n').split(/\s+/)) {
        if (isUrl(raw)) {
            skipped = true
            continue
        }
        const word = clean(raw)
        if (!word) continue
        if (current && current.length + 1 + word.length > MAX_CHARS) {
            parts.push(current)
            current = ''
        }
        current += current ? ` ${word}` : word
        if (/[.!?:;]$/.test(word) && current.length >= (parts.length === 0 ? FIRST_CHARS : MAX_CHARS)) {
            parts.push(current)
            current = ''
        }
    }
    if (current) parts.push(current)
    if (skipped) parts.push(NOTICE)
    return parts
}
