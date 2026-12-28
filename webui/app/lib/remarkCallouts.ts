// GitHub's callouts: a quote whose first line is `[!WARNING]` alone. Agents write them by habit, and
// without this the tag shows inside a plain quote. The quote becomes an `aside` that says its kind;
// `proseElements` draws it.
//
// It runs before `remarkBreaks`: the tag's own line ending is still in the text node.
import type { ReplyCalloutKind } from '@vizier/design'

/** The parts of an mdast node this plugin reads and writes. */
type Node = { type: string; value?: string; children?: Node[]; data?: Record<string, unknown> }

const TAG = /^\[!(note|tip|important|warning|caution)\][ \t]*(?:\r?\n|$)/i

function mark(node: Node): void {
    const first = node.children?.[0]
    const text = first?.type === 'paragraph' ? first.children?.[0] : undefined
    const match = text?.type === 'text' ? TAG.exec(text.value ?? '') : null
    if (!first?.children || !text || !match) return
    // Something other than a line ending follows on the same line, such as `[!NOTE] **bold**`.
    const next = first.children[1]
    if (match[0].length === text.value?.length && !match[0].endsWith('\n') && next && next.type !== 'break') return

    text.value = text.value?.slice(match[0].length)
    if (!text.value) first.children.splice(0, next?.type === 'break' ? 2 : 1)
    if (first.children.length === 0) node.children?.shift()
    const kind = match[1].toLowerCase() as ReplyCalloutKind
    node.data = { ...node.data, hName: 'aside', hProperties: { dataCallout: kind } }
}

function walk(node: Node): void {
    if (node.type === 'blockquote') mark(node)
    node.children?.forEach(walk)
}

/** A remark plugin: `> [!NOTE]` and its four siblings become callouts. */
export function remarkCallouts() {
    return (tree: Node) => {
        walk(tree)
    }
}
