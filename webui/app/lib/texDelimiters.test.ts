import { describe, expect, it } from 'vitest'
import { rewriteTexDelimiters } from './texDelimiters'

describe('TeX math delimiters', () => {
    it('rewrites inline \\( … \\) to dollars', () => {
        expect(rewriteTexDelimiters('a formula \\(e^{i\\pi}\\) here')).toBe('a formula $$e^{i\\pi}$$ here')
    })

    it('rewrites a display \\[ … \\] block alone on its lines', () => {
        const source = 'For a single input number:\n\n\\[\n\\text{output} = xw + b\n\\]'
        expect(rewriteTexDelimiters(source)).toBe('For a single input number:\n\n$$\n\\text{output} = xw + b\n$$')
    })

    it('rewrites a display block with blank lines inside', () => {
        const source = '\\[\n\n\\text{output} = xw + b\n\n\\]'
        expect(rewriteTexDelimiters(source)).toBe('$$\n\\text{output} = xw + b\n$$')
    })

    it('keeps a display formula mid-sentence inline', () => {
        expect(rewriteTexDelimiters('so \\[x^2\\] is the square')).toBe('so $$x^2$$ is the square')
    })

    it('leaves fenced and inline code untouched', () => {
        const source = '```\n\\[x^2\\]\n\\(y\\)\n```\nand `\\(z\\)` here'
        expect(rewriteTexDelimiters(source)).toBe(source)
    })

    it('leaves a single backslash and an escaped backslash alone', () => {
        const even = String.raw`a \\[not math\\] b`
        expect(rewriteTexDelimiters(even)).toBe(even)
        // `\\\[` is a literal backslash followed by a TeX delimiter.
        expect(rewriteTexDelimiters(String.raw`\\\[x\]`)).toBe(String.raw`\\$$x$$`)
    })

    it('leaves an unclosed delimiter as written', () => {
        const source = 'an open \\(x + 1 never closes'
        expect(rewriteTexDelimiters(source)).toBe(source)
    })

    it('ignores a LaTeX line break inside the formula, not a closing delimiter', () => {
        expect(rewriteTexDelimiters('\\[\na \\\\\nb\n\\]')).toBe('$$\na \\\\\nb\n$$')
    })
})
