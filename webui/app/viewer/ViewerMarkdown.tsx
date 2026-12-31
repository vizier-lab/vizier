// Markdown of a shared message. react-markdown without `rehype-raw`: raw HTML in the text is text,
// but for the few bare formatting tags `remarkInlineHtml` draws.
// A link follows the link rules (https, http, mailto; the host shown when the label hides it), any
// other scheme is plain text, and an image is never fetched: only its alt text is drawn.
import { CodeBlock, Prose } from '@vizier/design'
import { useId, useMemo, type ComponentProps } from 'react'
import ReactMarkdown from 'react-markdown'
import rehypeKatex from 'rehype-katex'
import remarkGfm from 'remark-gfm'
import remarkMath from 'remark-math'
import { SafeLink } from '../lib/generativeUi/registry/anchor'
import { highlightCode } from '../lib/highlight'
import { proseElements, scrollToTarget } from '../lib/proseElements'
import { remarkBreaks } from '../lib/remarkBreaks'
import { remarkCallouts } from '../lib/remarkCallouts'
import { remarkGuardedMath } from '../lib/remarkGuardedMath'
import { remarkInlineHtml } from '../lib/remarkInlineHtml'
import { rewriteTexDelimiters } from '../lib/texDelimiters'

// The guard comes before the breaks: the text it puts back is prose, and prose breaks on a
// newline like every other prose.
const PLUGINS: NonNullable<ComponentProps<typeof ReactMarkdown>['remarkPlugins']> = [remarkGfm, remarkMath, remarkGuardedMath, remarkInlineHtml, remarkCallouts, remarkBreaks]
const REHYPE: NonNullable<ComponentProps<typeof ReactMarkdown>['rehypePlugins']> = [rehypeKatex]

function Fenced({ text, lang }: { text: string; lang: string | undefined }) {
    const tokens = useMemo(() => highlightCode(text, lang), [text, lang])
    return <CodeBlock code={text} tokens={tokens} language={lang} />
}

const components: ComponentProps<typeof ReactMarkdown>['components'] = {
    ...proseElements,
    a: ({ node: _n, href, children, ...p }) =>
        href?.startsWith('#') ? (
            <a href={href} {...p} onClick={scrollToTarget}>
                {children}
            </a>
        ) : (
            <SafeLink href={href ?? ''} label={children} />
        ),
    img: ({ node: _n, alt }) => <span className="type-small text-faint">[image{alt ? `: ${alt}` : ''}]</span>,
    pre: ({ children }) => <>{children}</>,
    // The page's title is its one `h1`; a message's headings sit one level below it, so a
    // conversation never draws a second first-level heading or jumps a level.
    h1: ({ node: _n, children }) => <h2>{children}</h2>,
    h2: ({ node: _n, children }) => <h3>{children}</h3>,
    code: ({ className, children }) => {
        const text = String(children).replace(/\n$/, '')
        const lang = /language-([^\s]+)/.exec(className ?? '')?.[1]?.toLowerCase()
        if (!lang && !text.includes('\n')) return <code>{text}</code>
        return <Fenced text={text} lang={lang} />
    },
}

// The default URL transform drops `javascript:`; a link the rules refuse is text either way, and
// this keeps react-markdown from handing `SafeLink` a rewritten address.
const keepUrl = (url: string) => url

export function ViewerMarkdown({ children, size = 'reply' }: { children: string; size?: 'reply' | 'document' }) {
    const text = useMemo(() => rewriteTexDelimiters(children), [children])
    // Two messages may both have a footnote 1: each keeps its own ids.
    const id = useId()
    const rehypeOptions = useMemo(() => ({ clobberPrefix: `md${id.replace(/\W/g, '')}-` }), [id])
    return (
        <div className="min-w-0 max-w-full">
            <Prose size={size}>
                <ReactMarkdown remarkPlugins={PLUGINS} rehypePlugins={REHYPE} remarkRehypeOptions={rehypeOptions} components={components} urlTransform={keepUrl}>
                    {text}
                </ReactMarkdown>
            </Prose>
        </div>
    )
}
