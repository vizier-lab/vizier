import { renderToString } from 'react-dom/server'
import { MemoryRouter } from 'react-router'
import { describe, expect, it } from 'vitest'
import { EntityBroken } from '../../lib/entityLinks'
import { Markdown } from './Markdown'

/** A reply drawn as the chat draws it. */
const draw = (markdown: string) => renderToString(<Markdown>{markdown}</Markdown>)

/** The same, inside a router and an entity-link scope, as the chat and Memory draw it. */
const drawRouted = (markdown: string, broken?: ReadonlySet<string>) =>
    renderToString(
        <MemoryRouter>
            <EntityBroken.Provider value={broken ?? null}>
                <Markdown>{markdown}</Markdown>
            </EntityBroken.Provider>
        </MemoryRouter>
    )

/**
 * What the block actually reads, whatever it is coloured as: tags, React's hydration comments
 * and HTML entities taken out. A highlighted block is many elements where a plain one was one
 * string, so the source is asserted here rather than against the markup.
 */
const shown = (html: string) =>
    html
        // From the code itself: the language label and the copy button above it are chrome.
        .slice(html.indexOf('<pre'))
        .replace(/<!--.*?-->/g, '')
        .replace(/<[^>]*>/g, '')
        .replace(/&quot;/g, '"')
        .replace(/&#x27;/g, "'")
        .replace(/&lt;/g, '<')
        .replace(/&gt;/g, '>')
        .replace(/&amp;/g, '&')

/**
 * What the prose reads, without the markup around it. React's hydration comments separate two
 * text nodes, so they come out before the tags do.
 */
const text = (html: string) =>
    html
        .replace(/<!--.*?-->/g, '')
        .replace(/<[^>]*>/g, '')
        .replace(/&quot;/g, '"')
        .replace(/&#x27;/g, "'")
        .replace(/&lt;/g, '<')
        .replace(/&gt;/g, '>')
        .replace(/&amp;/g, '&')

describe('markdown code fences', () => {
    // The reply in the bug report: the plain text was right, the drawn block was not.
    it('draws a yaml fence as its source text', () => {
        const html = draw('```yaml\nagent:\n  name: oz\n  tools: [read_file]\n```')
        expect(shown(html)).toBe('agent:  name: oz  tools: [read_file]')
        expect(html).not.toContain('[object Object]')
    })

    it('draws a json fence as its source text', () => {
        const html = draw('```json\n{ "name": "oz", "tools": ["read_file"] }\n```')
        expect(shown(html)).toBe('{ "name": "oz", "tools": ["read_file"] }')
        expect(html).not.toContain('[object Object]')
    })

    it('names the language on the block', () => {
        expect(draw('```yaml\nkey: value\n```')).toContain('yaml')
    })

    it('draws a fence with no language', () => {
        const html = draw('```\nplain text\nsecond line\n```')
        expect(html).toContain('plain text')
        expect(html).toContain('second line')
    })

    it('draws inline code', () => {
        expect(draw('call `read_file` first')).toContain('<code>read_file</code>')
    })
})

describe('markdown line breaks', () => {
    // One rule everywhere: a newline is a line break, whether the text came from a chat or a document.
    it('draws a single newline as a line break', () => {
        expect(draw('one\ntwo')).toContain('<br/>')
    })

    it('draws a newline after inline markup', () => {
        expect(draw('**one**\ntwo')).toContain('<br/>')
    })

    it('breaks a continued line inside a list item', () => {
        expect(draw('- one\n  two')).toContain('<br/>')
    })

    it('draws a blank line as a paragraph, not as a break', () => {
        const html = draw('one\n\ntwo')
        expect(html).toContain('<p>one</p>')
        expect(html).toContain('<p>two</p>')
        expect(html).not.toContain('<br/>')
    })

    // The two ways to say "break here" must not stack into a double break.
    it('draws an explicit hard break once', () => {
        const brs = (markdown: string) => draw(markdown).match(/<br\/>/g)?.length ?? 0
        expect(brs('one  \ntwo')).toBe(1)
        expect(brs('one\\\ntwo')).toBe(1)
    })

    it('leaves a fenced block as source text', () => {
        const html = draw('```yaml\nagent:\n  name: oz\n```')
        expect(html).not.toContain('<br/>')
        expect(shown(html)).toBe('agent:  name: oz')
    })

    it('leaves an indented block as source text', () => {
        expect(draw('text:\n\n    one\n    two')).not.toContain('<br/>')
    })

    it('leaves a table row on one line', () => {
        const html = draw('| a | b |\n| - | - |\n| 1 | 2 |')
        expect(html).not.toContain('<br/>')
        expect(html).toContain('<td>1</td>')
    })

    it('leaves a heading on one line', () => {
        const html = draw('# one\ntwo')
        expect(html).not.toContain('<br/>')
        expect(html).toContain('<h1>one</h1>')
    })
})

describe('markdown highlighting', () => {
    // The block is drawn from tokens now, so each tone is a class of its own; the text is still
    // the source, which is what the tests above keep locking.
    it('colours a fence by its language', () => {
        const html = draw('```python\nfor x in hits:\n    print("db", 8)\n```')
        expect(html).toContain('text-code-keyword')
        expect(html).toContain('text-code-string')
        expect(shown(html)).toBe('for x in hits:    print("db", 8)')
        expect(html).not.toContain('[object Object]')
    })

    it('draws a fence in a language it does not highlight as its source', () => {
        const html = draw('```brainfuck\n+++.\n```')
        expect(html).toContain('+++.')
        expect(html).not.toContain('[object Object]')
    })
})

describe('markdown math', () => {
    it('draws inline math', () => {
        const html = draw('a formula $e^{i\\pi} + 1 = 0$ here')
        expect(html).toContain('class="katex"')
        // KaTeX draws the exponent as markup, not as the source it was given.
        expect(html).toContain('mord')
    })

    it('draws display math on its own line', () => {
        expect(draw('$$\n\\int_0^1 x^2\\,dx\n$$')).toContain('katex-display')
    })

    // A fence is source: the highlighter reads it as text and KaTeX never sees it. A price in
    // prose is the price of `$…$`; a fence is where it must not happen.
    it('leaves a dollar inside a fence alone', () => {
        const html = draw('```python\nprice = "$5"\n```')
        expect(html).not.toContain('class="katex"')
        expect(html).toContain('$5')
    })

    // The bug: a price in prose was read as a formula, and the words between the dollars were
    // drawn as math.
    it('reads a price in prose as prose', () => {
        const html = draw('The price is $5 and $10 total')
        expect(html).not.toContain('class="katex"')
        expect(text(html)).toBe('The price is $5 and $10 total')
    })

    it('reads shell variables in prose as prose', () => {
        const html = draw('Use $HOME and $PATH here')
        expect(html).not.toContain('class="katex"')
        expect(text(html)).toBe('Use $HOME and $PATH here')
    })

    // A formula is still a formula: the dollars around it are written like math.
    it('still reads a formula as math', () => {
        expect(draw('Let $x$ and $y$ be integers')).toContain('class="katex"')
    })

    // Models write LaTeX with TeX delimiters, which markdown reads as escaped brackets.
    it('draws display math written with \\[ … \\]', () => {
        const html = draw('For a single input number:\n\n\\[\n\\text{output} = xw + b\n\\]')
        expect(html).toContain('katex-display')
        expect(html).toContain('<p>For a single input number:</p>')
    })

    it('draws inline math written with \\( … \\)', () => {
        const html = draw('the value \\(x_1 + y_1\\) here')
        expect(html).toContain('class="katex"')
        // Underscores inside the formula stay math, not markdown emphasis.
        expect(html).not.toContain('<em>')
    })

    it('leaves TeX delimiters inside a fence as source', () => {
        const html = draw('```\n\\[\n\\text{output} = xw + b\n\\]\n```')
        expect(html).not.toContain('class="katex"')
        expect(shown(html)).toBe('\\[\\text{output} = xw + b\\]')
    })
})

describe('inline HTML', () => {
    /** Without React's hydration comments between two text nodes. */
    const bare = (markdown: string) => draw(markdown).replace(/<!--.*?-->/g, '')

    it('draws the bare formatting tags', () => {
        const html = draw('<u>under</u> x<sup>2</sup> H<sub>2</sub>O <mark>**hot**</mark> <kbd>Ctrl</kbd>')
        expect(html).toContain('<u>under</u>')
        expect(html).toContain('<sup>2</sup>')
        expect(html).toContain('<sub>2</sub>')
        expect(html).toContain('<mark><strong>hot</strong></mark>')
        expect(html).toMatch(/<kbd [^>]*>Ctrl<\/kbd>/)
    })

    it('breaks a line at <br>, in a table cell too', () => {
        expect(bare('| a |\n| - |\n| 1<br>2 |')).toMatch(/<td>1<br\/>\s*2<\/td>/)
    })

    it('keeps any other HTML, and an unclosed or crossed tag, as the text it is', () => {
        for (const md of ['a <u>b', 'a </u> b', 'a <u onclick="x()">b</u>', 'a <script>x</script>', 'a <img src=x onerror=y>']) {
            expect(text(draw(md))).toBe(md)
        }
        expect(bare('a <u>b <sup>c</u> d</sup>')).toContain('<u>b &lt;sup&gt;c</u> d&lt;/sup&gt;')
        expect(draw('`<u>x</u>`')).toContain('&lt;u&gt;')
    })
})

describe('callouts', () => {
    it('draws each of the five kinds, without its tag', () => {
        for (const kind of ['NOTE', 'TIP', 'IMPORTANT', 'WARNING', 'caution']) {
            const html = draw(`> [!${kind}]\n> Mind **this**.\n>\n> - one`)
            expect(html).toContain('<aside')
            expect(html).toContain('<strong>this</strong>')
            expect(html).toContain('<li>one</li>')
            expect(text(html)).not.toContain('[!')
        }
    })

    it('leaves any other quote a quote', () => {
        for (const md of ['> plain', '> [!NOTE] on the same line', '> [!NOTE]**x**', '> [!OTHER]\n> x']) {
            expect(draw(md)).toContain('<blockquote>')
            expect(draw(md)).not.toContain('<aside')
        }
    })
})

describe('footnotes', () => {
    it('stay in the page, and two messages keep their own', () => {
        const html = renderToString(
            <>
                <Markdown>{'a[^1]\n\n[^1]: first'}</Markdown>
                <Markdown>{'b[^1]\n\n[^1]: second'}</Markdown>
            </>
        )
        const refs = [...html.matchAll(/href="#([^"]+-fn-1)"/g)].map((m) => m[1])
        expect(new Set(refs).size).toBe(2)
        for (const id of refs) expect(html).toContain(`<li id="${id}"`)
        expect(html).not.toContain('target="_blank"')
    })
})

describe('task lists', () => {
    it('says which are done', () => {
        const html = draw('- [x] one\n- [ ] two')
        expect(html).not.toContain('<input')
        expect(html).toContain('Done:')
        expect(html).toContain('To do:')
    })
})

describe('markdown diagrams', () => {
    // Drawn on the client, so a render without effects shows the source — which is also the
    // fallback when mermaid cannot parse it.
    it('shows a mermaid fence as its source until it is drawn', () => {
        const html = draw('```mermaid\ngraph TD\n  a --> b\n```')
        expect(html).toContain('graph TD')
        expect(html).toContain('a --&gt; b')
        expect(html).toContain('mermaid')
    })
})

describe('entity links in markdown (spec 066)', () => {
    it('renders a live entity link as an internal link', () => {
        expect(drawRouted('[report](/oz/artifacts?artifact=report)')).toContain('href="/oz/artifacts?artifact=report"')
    })

    it('draws a link into Vizier as a key of its kind, and a website as a link', () => {
        expect(drawRouted('[a](/oz/memory/infra/qdrant)')).toContain('data-entity-key="memory"')
        expect(drawRouted('[a](/oz/tasks/weekly)')).toContain('data-entity-key="task"')
        expect(drawRouted('[a](/oz/settings)')).not.toContain('data-entity-key="')
        expect(draw('[a](https://example.com)')).not.toContain('data-entity-key="')
    })

    it('renders a resolved-missing entity link broken, going nowhere', () => {
        const html = drawRouted('[gone](/oz/artifacts?artifact=gone)', new Set(['artifact:gone']))
        expect(html).not.toContain('href=')
        expect(html).toContain('Not found')
        expect(html).toContain('line-through')
    })

    it('renders entity links optimistically live before a scope resolves them', () => {
        expect(drawRouted('[gone](/oz/artifacts?artifact=gone)')).toContain('href="/oz/artifacts?artifact=gone"')
    })

    it('leaves non-entity internal links (a memory link) alone', () => {
        const html = drawRouted('[memory](/oz/memory/research/notes)', new Set(['artifact:gone']))
        expect(html).toContain('href="/oz/memory/research/notes"')
    })

    it('links `[[kind:name]]` text for the agent it is given, and leaves it as text without one', () => {
        const md = 'Ran [[task:weekly-report|the weekly task]].'
        const linked = renderToString(
            <MemoryRouter>
                <Markdown entities="oz">{md}</Markdown>
            </MemoryRouter>
        )
        expect(linked).toContain('href="/oz/tasks/weekly-report"')
        expect(linked).toContain('the weekly task')
        const plain = renderToString(
            <MemoryRouter>
                <Markdown>{md}</Markdown>
            </MemoryRouter>
        )
        expect(plain).not.toContain('href=')
    })
})

describe('links to other sites', () => {
    it('keep their text, so a message that is only a URL is not an empty bubble', () => {
        const html = draw('https://s.shopee.co.id/9zjKTp')
        expect(html).toContain('target="_blank"')
        expect(html).toMatch(/<a [^>]*>https:\/\/s\.shopee\.co\.id\/9zjKTp<\/a>/)
        expect(draw('[the docs](https://example.com/docs)')).toMatch(/<a [^>]*>the docs<\/a>/)
    })
})
