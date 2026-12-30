import { CodeBlock, EntityKey, MentionChip, Prose } from '@vizier/design'
import { createContext, memo, useContext, useId, useMemo, type ComponentProps, type ReactNode } from 'react'
import ReactMarkdown from 'react-markdown'
import rehypeKatex from 'rehype-katex'
import { Link, useHref, useLinkClickHandler } from 'react-router'
import remarkGfm from 'remark-gfm'
import remarkMath from 'remark-math'
import { EntityBroken, entityFromHref, linkKey, rewriteEntityLinks, type LinkTarget } from '../../lib/entityLinks'
import { highlightCode } from '../../lib/highlight'
import { proseElements, scrollToTarget } from '../../lib/proseElements'
import { remarkBreaks } from '../../lib/remarkBreaks'
import { remarkCallouts } from '../../lib/remarkCallouts'
import { remarkGuardedMath } from '../../lib/remarkGuardedMath'
import { remarkInlineHtml } from '../../lib/remarkInlineHtml'
import { remarkSlashWords } from '../../lib/remarkSlashWords'
import { rewriteTexDelimiters } from '../../lib/texDelimiters'
import { Mermaid } from './Mermaid'

type Props = {
    children: string
    size?: ComponentProps<typeof Prose>['size']
    tone?: ComponentProps<typeof Prose>['tone']
    /** A person's message: every `/word` in it is drawn in the live colour. */
    slashWords?: boolean
    /** The agent whose `[[artifact:x]]` and `[[bundle/document]]` links the text may carry: they become links
     * to that agent's pages. Unset, they stay text. */
    entities?: string
}

// Module level: a fresh plugin array on every render re-parses the whole document each time.
// The guard comes before the breaks: the text it puts back is prose, and prose breaks on a
// newline like every other prose.
const PLUGINS: NonNullable<ComponentProps<typeof ReactMarkdown>['remarkPlugins']> = [remarkGfm, remarkMath, remarkGuardedMath, remarkInlineHtml, remarkCallouts, remarkBreaks]
const PERSON_PLUGINS: NonNullable<ComponentProps<typeof ReactMarkdown>['remarkPlugins']> = [...PLUGINS, remarkSlashWords]

// KaTeX is the one rehype pass. It rewrites math nodes only — `inlineMath` and `math`, which
// `remarkMath` produced — so a fence's text is still the source when `code` reads it below.
const REHYPE: NonNullable<ComponentProps<typeof ReactMarkdown>['rehypePlugins']> = [rehypeKatex]

/**
 * A fenced block: a diagram for mermaid, highlighted code for everything else. The tokens are
 * computed once per fence rather than per render, which is why this is a component of its own.
 */
function Fenced({ text, lang }: { text: string; lang: string | undefined }) {
    const tokens = useMemo(() => highlightCode(text, lang), [text, lang])
    if (lang === 'mermaid') return <Mermaid code={text} />
    return <CodeBlock code={text} tokens={tokens} language={lang} />
}

/**
 * Who a Workspace message may name. A mention drawn as inline code (`mentionsAsCode`) whose handle is
 * in `handles` shows as a chip instead, the signed-in person's in the colour that means "you".
 * Outside a Workspace there is no value, and it stays inline code.
 */
export const MentionHandles = createContext<{ handles: ReadonlySet<string>; me: string } | null>(null)

function InlineCode({ text }: { text: string }) {
    const mentions = useContext(MentionHandles)
    const handle = text.startsWith('@') ? text.slice(1) : null
    if (mentions && handle && mentions.handles.has(handle)) {
        return <MentionChip data-agent={handle} handle={handle} tone={handle === mentions.me ? 'you' : 'resolved'} />
    }
    return <code>{text}</code>
}

/** A link to something of an agent's: a key, which still opens in a new tab when asked to. */
function EntityLink({ to, kind, children }: { to: string; kind: LinkTarget['kind']; children: ReactNode }) {
    return (
        <EntityKey kind={kind} href={useHref(to)} onClick={useLinkClickHandler(to)}>
            {children}
        </EntityKey>
    )
}

const components: ComponentProps<typeof ReactMarkdown>['components'] = {
    ...proseElements,
    // A link into the app (a memory wiki link) stays in the tab; anything else opens a new one.
    // An entity link the enclosing scope resolved as missing draws broken, and goes nowhere.
    a: ({ node: _n, href, children, ...p }) => {
        if (href?.startsWith('/') && !href.startsWith('//')) {
            const Broken = useContext(EntityBroken)
            const entity = entityFromHref(href)
            if (entity && Broken?.has(linkKey(entity.kind, entity.name)))
                return (
                    <span className="text-faint line-through" title="Not found">
                        {children}
                    </span>
                )
            if (entity) return <EntityLink to={href} kind={entity.kind}>{children}</EntityLink>
            return <Link to={href} {...p}>{children}</Link>
        }
        if (href?.startsWith('#')) return <a href={href} {...p} onClick={scrollToTarget}>{children}</a>
        return (
            <a href={href} {...p} target="_blank" rel="noreferrer noopener">
                {children}
            </a>
        )
    },
    // An image from another site is sent no referrer: the app's origin is nobody's business, and
    // hosts that refuse foreign referrers (hotlink protection) still serve a request without one.
    // Capped so a large picture cannot take over the screen; its aspect ratio is kept.
    img: ({ node: _n, className, ...p }) => (
        <img
            {...p}
            className={['inline-block h-auto max-h-[min(50vh,420px)] w-auto max-w-full rounded-md', className].filter(Boolean).join(' ')}
            referrerPolicy="no-referrer"
            loading="lazy"
        />
    ),
    // No rehype pass may rewrite a block: `code` reads its children as the source text, and a plugin
    // that highlights (rehype-highlight) replaces that text with elements, which draws as [object Object].
    pre: ({ children }) => <>{children}</>,
    code: ({ className, children }) => {
        const text = String(children).replace(/\n$/, '')
        const lang = /language-([^\s]+)/.exec(className ?? '')?.[1]?.toLowerCase()
        if (!lang && !text.includes('\n')) return <InlineCode text={text} />
        return <Fenced text={text} lang={lang} />
    },
}

/**
 * Markdown in a reply or document: react-markdown inside the library's Prose.
 *
 * A single newline is a line break everywhere, as it is in a chat: CommonMark calls that a soft break
 * and draws it as a space, so `remarkBreaks` turns it into a `<br/>`. One rule for every surface, so a
 * reply and the Core page holding the same text cannot disagree. Fenced blocks, inline code and tables
 * are untouched.
 *
 * Two things are drawn rather than printed: a fenced block (highlighted, wrapped, or a mermaid
 * diagram) and math (`$…$` and `$$…$$`, through KaTeX). A fence always wins: `$` inside one is
 * source, because the highlighter reads it as text and KaTeX never sees it.
 *
 * Memoized because parsing is the costly part of a chat: the list around it renders often, and the
 * same words must not be parsed again. Keep every prop a primitive, or the memo does nothing.
 */
export const Markdown = memo(function Markdown({ children, size = 'reply', tone, slashWords, entities }: Props) {
    const text = useMemo(() => {
        const source = rewriteTexDelimiters(children)
        return entities ? rewriteEntityLinks(entities, source) : source
    }, [entities, children])
    // Two messages may both have a footnote 1: each keeps its own ids.
    const id = useId()
    const rehypeOptions = useMemo(() => ({ clobberPrefix: `md${id.replace(/\W/g, '')}-` }), [id])
    return (
        <Prose size={size} tone={tone}>
            <ReactMarkdown remarkPlugins={slashWords ? PERSON_PLUGINS : PLUGINS} rehypePlugins={REHYPE} remarkRehypeOptions={rehypeOptions} components={components}>
                {text}
            </ReactMarkdown>
        </Prose>
    )
})
