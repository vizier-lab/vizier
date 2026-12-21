// Models write LaTeX with `\(...\)` (inline) and `\[...\]` (display). remark-math reads only
// `$`/`$$`, and markdown reads `\[` as an escaped `[`, so a formula written the TeX way showed
// as broken brackets: `[` `\text{output} = xw + b` `]`.
//
// This rewrites the TeX delimiters to dollars before parsing, so remark-math and KaTeX handle
// them like any other formula. Code is copied as written: a fence or inline span is source.

/** Opening fence at the start of a line: up to three spaces, then three or more backticks or tildes. */
const FENCE_OPEN = /^[ \t]{0,3}(`{3,}|~{3,})/

/** A fence closes with the same character, at least the opening count, and nothing else on the line. */
const FENCE_CLOSE = /^[ \t]{0,3}(`{3,}|~{3,})[ \t]*$/

/** Where the line that starts at `from` ends, including its line ending. */
function lineEnd(source: string, from: number): number {
    const at = source.indexOf('\n', from)
    return at === -1 ? source.length : at + 1
}

/** The number of backslashes directly before `at`: odd means a backslash there is escaped. */
function backslashesBefore(source: string, at: number): number {
    let n = 0
    while (at - 1 - n >= 0 && source[at - 1 - n] === '\\') n += 1
    return n
}

/** The end of a backtick run starting at `from`: a code span opens with a run of n backticks. */
function backtickRun(source: string, from: number): number {
    let n = 1
    while (source[from + n] === '`') n += 1
    return n
}

/**
 * The index of the closing backtick run of exactly `size` backticks, or -1. A code span cannot
 * cross a blank line, so a stray backtick does not swallow the rest of the document.
 */
function findCodeSpanClose(source: string, from: number, size: number): number {
    let i = from
    while (i < source.length) {
        if (source[i] === '\n') {
            const next = i + 1
            if (next >= source.length || source[next] === '\n' || source[next] === '\r') return -1
        }
        if (source[i] !== '`') {
            i += 1
            continue
        }
        const run = backtickRun(source, i)
        if (run === size) return i
        i += run
    }
    return -1
}

/**
 * The index of the backslash starting the closing delimiter (`\)` or `\]`) at or after `from`,
 * or -1. A backslash that is itself escaped (`\\)`) is a LaTeX line break, not the delimiter.
 */
function findClosingDelimiter(source: string, from: number, close: ')' | ']'): number {
    for (let i = from; i < source.length - 1; i += 1) {
        if (source[i] === '\\' && source[i + 1] === close && backslashesBefore(source, i) % 2 === 0) return i
    }
    return -1
}

/**
 * Rewrite `\(...\)` to `$$...$$` and `\[...\]` to a display `$$` block (or an inline pair when
 * the delimiters sit inside prose) so remark-math parses the formula. Code fences and inline
 * code are copied untouched.
 */
export function rewriteTexDelimiters(source: string): string {
    let out = ''
    let i = 0
    let fence: { char: string; size: number } | null = null

    while (i < source.length) {
        if (i === 0 || source[i - 1] === '\n') {
            const end = lineEnd(source, i)
            const line = source.slice(i, end)
            if (fence) {
                const close = FENCE_CLOSE.exec(line.replace(/\r?\n$/, ''))
                if (close && close[1][0] === fence.char && close[1].length >= fence.size) fence = null
                out += line
                i = end
                continue
            }
            const open = FENCE_OPEN.exec(line)
            // A backtick fence's info string may not hold a backtick: otherwise it is inline code.
            const isFence = open && !(open[1][0] === '`' && line.slice(open[0].length).includes('`'))
            if (isFence) {
                fence = { char: open[1][0], size: open[1].length }
                out += line
                i = end
                continue
            }
        }

        const char = source[i]

        if (char === '`') {
            const run = backtickRun(source, i)
            const close = findCodeSpanClose(source, i + run, run)
            if (close !== -1) {
                out += source.slice(i, close + run)
                i = close + run
                continue
            }
            out += source.slice(i, i + run)
            i += run
            continue
        }

        if (
            char === '\\' &&
            backslashesBefore(source, i) % 2 === 0 &&
            (source[i + 1] === '(' || source[i + 1] === '[')
        ) {
            const open = source[i + 1]
            const close = findClosingDelimiter(source, i + 2, open === '(' ? ')' : ']')
            if (close !== -1) {
                const content = source.slice(i + 2, close).trim()
                if (content !== '') {
                    let replacement = `$$${content}$$`
                    if (open === '[') {
                        // A display formula alone on its lines becomes a flow `$$` block, which
                        // rehype-katex draws as display math; mid-sentence it stays inline.
                        const before = source.slice(source.lastIndexOf('\n', i - 1) + 1, i)
                        const after = source.slice(close + 2, lineEnd(source, close + 2))
                        if (before.trim() === '' && after.trim() === '') replacement = `$$\n${content}\n$$`
                    }
                    out += replacement
                    i = close + 2
                    continue
                }
            }
            out += char
            i += 1
            continue
        }

        out += char
        i += 1
    }

    return out
}
