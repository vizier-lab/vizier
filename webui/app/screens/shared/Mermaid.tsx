// A ```mermaid fence drawn as a diagram, by Pele.
//
// The renderer is imported the first time a diagram is met, with only the kind of diagram it needs,
// and never with the app. Its colours are CSS variables that `DiagramBlock` takes from the theme, so
// a theme change needs no redraw. A fence it can't draw stays as its source, which is the text the
// reply actually said, with the reason once the text has stopped arriving.
import { CodeBlock, DiagramBlock } from '@vizier/design'
import { memo, useEffect, useId, useRef, useState } from 'react'

/** A reply is written as it is read: a fence that is still growing is left alone this long. */
const QUIET_MS = 400
/** A fence that fails while its end may still be on the way isn't called broken yet. */
const SETTLED_MS = 1200
const FONT_SIZE = 14

type Drawn = { code: string; svg: string } | { code: string; why: string }

async function draw(code: string, idPrefix: string, maxWidth: number | undefined): Promise<Drawn> {
    const { renderAsync } = await import('pele/lazy')
    const fontFamily = getComputedStyle(document.documentElement).getPropertyValue('--font-sans').trim() || 'sans-serif'
    // Labels are measured as they are laid out, so the font has to be there first.
    await document.fonts?.load(`${FONT_SIZE}px ${fontFamily}`).catch(() => undefined)
    try {
        // A diagram comes from model output: it may not link anywhere or load a picture.
        const { svg } = await renderAsync(code, { idPrefix, fontFamily, fontSize: FONT_SIZE, maxWidth, links: false, images: false })
        return { code, svg }
    } catch (e) {
        const line = (e as { line?: unknown }).line
        return { code, why: typeof line === 'number' ? `Couldn’t draw this diagram: line ${line} isn’t valid.` : 'Couldn’t draw this diagram.' }
    }
}

/** A mermaid fence: the drawn diagram, or its source while it is being drawn or if it cannot be. */
export const Mermaid = memo(function Mermaid({ code }: { code: string }) {
    const id = `diagram-${useId().replace(/[^\w-]/g, '')}`
    const box = useRef<HTMLDivElement>(null)
    const [drawn, setDrawn] = useState<Drawn | null>(null)
    const first = useRef(true)

    useEffect(() => {
        let live = true
        let telling: ReturnType<typeof setTimeout> | undefined
        const start = setTimeout(
            () => {
                first.current = false
                // On a narrow screen a wide diagram is laid out downwards instead.
                draw(code, id, box.current?.clientWidth || undefined).then(
                    (next) => {
                        if (!live) return
                        if ('svg' in next) setDrawn(next)
                        else telling = setTimeout(() => setDrawn(next), SETTLED_MS)
                    },
                    // The renderer itself didn't load: the source is already showing.
                    () => undefined
                )
            },
            first.current ? 0 : QUIET_MS
        )
        return () => {
            live = false
            clearTimeout(start)
            clearTimeout(telling)
        }
    }, [code, id])

    const now = drawn?.code === code ? drawn : null
    return (
        <div ref={box} className="min-w-0">
            {now && 'svg' in now ? <DiagramBlock code={code} svg={now.svg} /> : <CodeBlock code={code} language="mermaid" note={now?.why} />}
        </div>
    )
})
