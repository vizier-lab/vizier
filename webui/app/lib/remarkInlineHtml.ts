// Markdown has no mark for underline, a raised or lowered letter, a highlight or a key, so models
// write those as HTML. Raw HTML stays text here (there is no `rehype-raw`, on purpose: a reply is
// not trusted markup), but these few tags carry no behaviour, so a bare pair of them is drawn.
//
// Only a tag with no attributes counts, and only a pair closed inside the same paragraph, heading
// or cell. Everything else, an unclosed `<u>` included, is still the text that was written.

/** The parts of an mdast node this plugin reads and writes. */
type Node = { type: string; value?: string; children?: Node[]; data?: Record<string, unknown> }

const TAG = /^<(\/?)(u|ins|sup|sub|mark|kbd|b|strong|i|em|s|del)>$/i
const BREAK = /^<br\s*\/?>$/i

/** A paragraph that is an `<br>` alone parses as a block; anywhere else it is inline. */
const isBreak = (node: Node) => node.type === 'html' && BREAK.test((node.value ?? '').trim())

function pair(children: Node[]): Node[] {
    // Each open tag holds what follows it until its closing tag turns up.
    const open: { tag: string; source: Node; held: Node[] }[] = []
    const root: Node[] = []
    const into = () => open[open.length - 1]?.held ?? root

    /** Give up on the innermost open tag: it goes back as it was written, then what it held. */
    const release = () => {
        const last = open.pop()
        if (last) into().push(last.source, ...last.held)
    }

    for (const child of children) {
        if (isBreak(child)) {
            into().push({ type: 'break' })
            continue
        }
        const match = child.type === 'html' ? TAG.exec(child.value ?? '') : null
        const tag = match?.[2].toLowerCase()
        if (!match || !tag) {
            into().push(child)
        } else if (!match[1]) {
            open.push({ tag, source: child, held: [] })
        } else if (open.some((o) => o.tag === tag)) {
            while (open[open.length - 1].tag !== tag) release()
            const { held } = open.pop()!
            into().push({ type: 'inlineHtml', children: held, data: { hName: tag } })
        } else {
            into().push(child)
        }
    }
    while (open.length > 0) release()
    return root
}

function walk(node: Node): void {
    if (!node.children) return
    node.children.forEach(walk)
    if (node.children.some((c) => c.type === 'html')) node.children = pair(node.children)
}

/** A remark plugin: `<u>`, `<sup>`, `<sub>`, `<mark>`, `<kbd>`, `<br>` and the like are drawn. */
export function remarkInlineHtml() {
    return (tree: Node) => {
        walk(tree)
    }
}
