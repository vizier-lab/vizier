// @vitest-environment happy-dom
import { describe, expect, it } from 'vitest'
import { MAX_QUOTE, prose, quote, referenceMetadata, referencesOf, wholeWords, type Reference } from './references'

describe('references', () => {
    it('come back from a request as they were sent', () => {
        const list: Reference[] = [
            { kind: 'quote', text: 'the counts match', uid: 'r1' },
            { kind: 'file', name: 'counts.csv' },
        ]
        expect(referencesOf(referenceMetadata(list))).toEqual(list)
        expect(referenceMetadata([])).toBeNull()
    })

    it('are none in metadata that is not theirs', () => {
        for (const m of [null, undefined, {}, { replying_to: 'x' }, { replying_to: [null, {}, { quote: 3 }] }]) expect(referencesOf(m)).toEqual([])
    })

    it('quote one line, cut where it is long, and name only a stored message', () => {
        expect(quote('  two\n\nlines ', 'r1')).toEqual({ kind: 'quote', text: 'two lines', uid: 'r1' })
        expect(quote('words', 'live-res-1')).toEqual({ kind: 'quote', text: 'words' })
        expect(quote(' \n ')).toBeNull()
        expect((quote('a'.repeat(5000)) as { text: string }).text).toHaveLength(MAX_QUOTE + 1)
    })

    it('keep the words of two blocks apart, and leave controls out', () => {
        const said = document.createElement('div')
        said.innerHTML = '<h2>Plan</h2><p>Add <b>columns</b>.</p><ul><li>one</li><li>two</li></ul><pre><button>Copy</button><code>x</code></pre>'
        expect(quote(prose(said))).toMatchObject({ text: 'Plan Add columns. one two x' })
    })

    it('grow a selection to whole words', () => {
        const node = document.body.appendChild(document.createElement('p')).appendChild(document.createTextNode('In three steps. Add columns first.'))
        const select = (from: number, to: number) => {
            const r = document.createRange()
            r.setStart(node, from)
            r.setEnd(node, to)
            return wholeWords(r)
        }
        expect(select(1, 22)).toBe('In three steps. Add columns')
        expect(select(3, 8)).toBe('three')
    })
})
