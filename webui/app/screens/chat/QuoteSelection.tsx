import { QuoteButton } from '@vizier/design'
import { useEffect, useState, type RefObject } from 'react'
import { quote, wholeWords, type Reference } from '../../lib/references'

type At = { left: number; top: number; reference: Reference }

/** Room the button needs above the selection, and its rough width. */
const ABOVE = 46
const WIDTH = 140

type Props = {
    scroller: RefObject<HTMLElement | null>
    topInset: number
    onQuote: (reference: Reference) => void
    /** What a selection outside a conversation quotes. Keep it stable. Left out, only an agent's messages are quoted. */
    read?: (range: Range) => Reference | null
    /** The button's words. */
    label?: string
}

/** The words selected in one of the agent's messages (`data-quotable`, its uid). */
function said(range: Range): Reference | null {
    const from = range.commonAncestorContainer
    const message = (from instanceof Element ? from : from.parentElement)?.closest<HTMLElement>('[data-quotable]')
    return message ? quote(wholeWords(range), message.dataset.quotable) : null
}

/**
 * Offers a reply to the words selected in what `scroller` holds.
 * Drawn inside the positioned box around `scroller`, so it goes with that box, and goes away once
 * the page under it moves. A phone shows its own menu over a selection: there the reply button
 * under a message does this.
 */
export function QuoteSelection({ scroller, topInset, onQuote, read = said, label }: Props) {
    const [at, setAt] = useState<At | null>(null)

    useEffect(() => {
        const el = scroller.current
        if (!el || window.matchMedia?.('(pointer: coarse)').matches) return
        const look = () => {
            const selection = document.getSelection()
            if (!selection?.rangeCount || selection.isCollapsed) return setAt(null)
            const range = selection.getRangeAt(0)
            const reference = el.contains(range.commonAncestorContainer) ? read(range) : null
            const first = range.getClientRects()[0]
            if (!reference || !first) return setAt(null)
            const box = el.getBoundingClientRect()
            const above = first.top - box.top - ABOVE
            setAt({
                reference,
                left: Math.max(8, Math.min(first.left - box.left, box.width - WIDTH)),
                top: above > topInset ? above : range.getBoundingClientRect().bottom - box.top + 6,
            })
        }
        // After the press: the selection a click clears is still there while the button goes up.
        const settle = () => window.setTimeout(look)
        const cleared = () => {
            if (document.getSelection()?.isCollapsed !== false) setAt(null)
        }
        const close = () => setAt(null)
        const onKey = (e: KeyboardEvent) => {
            if (e.key === 'Escape') close()
        }
        document.addEventListener('pointerup', settle)
        document.addEventListener('keyup', onSelectKey)
        document.addEventListener('selectionchange', cleared)
        document.addEventListener('keydown', onKey)
        el.addEventListener('scroll', close)
        function onSelectKey(e: KeyboardEvent) {
            if (e.shiftKey || e.key === 'Shift') look()
        }
        return () => {
            document.removeEventListener('pointerup', settle)
            document.removeEventListener('keyup', onSelectKey)
            document.removeEventListener('selectionchange', cleared)
            document.removeEventListener('keydown', onKey)
            el.removeEventListener('scroll', close)
        }
    }, [scroller, topInset, read])

    if (!at) return null
    return (
        <div className="absolute z-20 animate-fade-in" style={{ left: at.left, top: at.top }}>
            <QuoteButton
                onClick={() => {
                    onQuote(at.reference)
                    document.getSelection()?.removeAllRanges()
                    setAt(null)
                }}
            >
                {label}
            </QuoteButton>
        </div>
    )
}
