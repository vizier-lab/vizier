/** The query's words, lowercase. */
export const wordsOf = (q: string) => q.toLowerCase().split(/\s+/).filter(Boolean)

/** Whether every word is somewhere in one of the texts. */
export function matchesAll(words: string[], ...texts: (string | undefined)[]) {
    const all = texts.filter(Boolean).join(' ').toLowerCase()
    return words.every((w) => all.includes(w))
}

/** Where the words are in `text`, as sorted character ranges that don't overlap, to show bold. */
export function ranges(text: string, words: string[]): [number, number][] {
    const chars = Array.from(text.toLowerCase())
    const found: [number, number][] = []
    for (const word of words) {
        const target = Array.from(word)
        for (let i = 0; i + target.length <= chars.length; i += 1) {
            if (target.every((c, k) => chars[i + k] === c)) {
                found.push([i, i + target.length])
                break
            }
        }
    }
    found.sort((a, b) => a[0] - b[0])
    return found.reduce<[number, number][]>((out, [start, end]) => {
        const last = out[out.length - 1]
        if (last && start <= last[1]) last[1] = Math.max(last[1], end)
        else out.push([start, end])
        return out
    }, [])
}

/** Whether `a` is `b` but for one letter added, dropped, changed or swapped. */
function oneEdit(a: string, b: string): boolean {
    if (a === b || Math.abs(a.length - b.length) > 1) return false
    let i = 0
    while (i < a.length && a[i] === b[i]) i += 1
    if (a.length === b.length) return a.slice(i + 1) === b.slice(i + 1) || (a[i] === b[i + 1] && a[i + 1] === b[i] && a.slice(i + 2) === b.slice(i + 2))
    const [short, long] = a.length < b.length ? [a, b] : [b, a]
    return short.slice(i) === long.slice(i + 1)
}

/** A word of one of the `names` that the person may have meant by `q`. */
export function suggest(q: string, names: string[]): string | undefined {
    const typed = q.toLowerCase()
    if (typed.length < 3) return undefined
    return names.flatMap((n) => n.split(/\s+/)).find((word) => oneEdit(typed, word.toLowerCase()))
}
