// @vitest-environment happy-dom
import { describe, expect, it } from 'vitest'
import { artifactText, linesOf, MAX_QUOTE, prose, quote, referenceMetadata, referenceSource, referencesOf, sameReference, wholeWords, type Reference } from './references'

describe('references', () => {
    it('come back from a request as they were sent', () => {
        const list: Reference[] = [
            { kind: 'quote', text: 'the counts match', uid: 'r1' },
            { kind: 'file', name: 'counts.csv' },
        ]
        expect(referencesOf(referenceMetadata(list))).toEqual(list)
        expect(referenceMetadata([])).toBeNull()
    })

    it('of a project come back too, quotes and mentions apart', () => {
        const list: Reference[] = [
            { kind: 'artifact', path: 'src/stream.rs', lines: [5, 7], text: 'subs.retain(|tx| {\n  true\n})' },
            { kind: 'artifact', path: 'plan.md', text: 'one step' },
            { kind: 'page', page: 'http://localhost:3000/', text: 'Sign in' },
            { kind: 'path', path: 'src/ws.rs' },
            { kind: 'folder', path: 'src' },
            { kind: 'run', run: 'r1', command: 'cargo test' },
        ]
        const sent = referenceMetadata(list) as { replying_to: unknown[]; mentions: unknown[] }
        expect(sent.replying_to[0]).toEqual({ path: 'src/stream.rs', lines: [5, 7], quote: 'subs.retain(|tx| {\n  true\n})' })
        expect(sent.mentions).toEqual([{ path: 'src/ws.rs' }, { path: 'src/' }, { run: 'r1', command: 'cargo test' }])
        expect(referencesOf(sent)).toEqual(list)
        expect(list.map(referenceSource)).toEqual(['stream.rs:5–7', 'plan.md', 'localhost:3000/', undefined, undefined, undefined])
    })

    it('are the same only from the same place', () => {
        const at = (path: string): Reference => ({ kind: 'artifact', path, text: '}' })
        expect(sameReference(at('a.rs'), at('a.rs'))).toBe(true)
        expect(sameReference(at('a.rs'), at('b.rs'))).toBe(false)
    })

    it('keep the lines of code, and know which they are', () => {
        expect(artifactText('\n  a\n    b\n\n')).toBe('  a\n    b')
        expect(artifactText(' \n ')).toBeNull()
        const file = document.body.appendChild(document.createElement('div'))
        file.innerHTML = '<div data-line="4"><i>let a</i></div><div data-line="5"><i>let b</i></div>'
        const r = document.createRange()
        r.setStart(file.querySelectorAll('i')[0].firstChild!, 1)
        r.setEnd(file.querySelectorAll('i')[1].firstChild!, 2)
        expect(linesOf(r)).toEqual([4, 5])
        const plain = document.createElement('p')
        plain.textContent = 'x'
        r.selectNodeContents(plain)
        expect(linesOf(r)).toBeUndefined()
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
