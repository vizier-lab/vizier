// What of the page can be scrolled, for scroll.rs. Evaluated in the isolated world as
// `(this file)(what, x, y)`.
(what, px, py) => {
    const SLACK = 2
    const rootOf = (doc) => doc.scrollingElement || doc.documentElement
    const styleOf = (el) => el.ownerDocument.defaultView.getComputedStyle(el)
    const locked = (overflow) => overflow === 'hidden' || overflow === 'clip'

    // The window takes its overflow from <html>, or from <body> when <html> sets none.
    const windowOverflow = (doc) => {
        const html = styleOf(doc.documentElement).overflowY
        return html === 'visible' && doc.body ? styleOf(doc.body).overflowY : html
    }
    const lendsOverflow = (el) => el === el.ownerDocument.body && styleOf(el.ownerDocument.documentElement).overflowY === 'visible'

    const isRoot = (el) => el === rootOf(el.ownerDocument)
    const viewOf = (el) => (isRoot(el) ? el.ownerDocument.defaultView.innerHeight : el.clientHeight)
    const scrollsDown = (el) => {
        if (el.scrollHeight <= viewOf(el) + SLACK) return false
        if (isRoot(el)) return !locked(windowOverflow(el.ownerDocument))
        return !lendsOverflow(el) && /^(auto|scroll|overlay)$/.test(styleOf(el).overflowY)
    }
    const scrollsAcross = (el) => {
        if (isRoot(el)) return el.scrollWidth > el.ownerDocument.defaultView.innerWidth + SLACK
        return el.scrollWidth > el.clientWidth + SLACK && !lendsOverflow(el) && /^(auto|scroll|overlay)$/.test(styleOf(el).overflowX)
    }

    const measure = (el) => {
        const can = scrollsDown(el)
        const y = Math.round(el.scrollTop)
        return {
            y,
            height: Math.round(can ? el.scrollHeight : viewOf(el)),
            view: Math.round(viewOf(el)),
            more_below: can && el.scrollTop + viewOf(el) < el.scrollHeight - SLACK,
        }
    }

    // The deepest element at a point, through open shadow roots and same-origin frames. `blind`
    // when what is there cannot be looked into.
    const hit = (x, y) => {
        let scope = document
        let el = null
        for (;;) {
            const next = scope.elementFromPoint(x, y)
            if (!next || next === el) return { el, blind: false }
            el = next
            if (el.shadowRoot) {
                scope = el.shadowRoot
            } else if (el.tagName === 'IFRAME' || el.tagName === 'FRAME') {
                let inner = null
                try {
                    inner = el.contentDocument
                } catch {}
                if (!inner) return { el, blind: true }
                const box = el.getBoundingClientRect()
                x -= box.left + el.clientLeft
                y -= box.top + el.clientTop
                scope = inner
            } else {
                return { el, blind: el.tagName.includes('-') }
            }
        }
    }
    const above = (el) => {
        const up = el.assignedSlot || el.parentElement || el.getRootNode().host
        return up || el.ownerDocument.defaultView?.frameElement || null
    }
    const chain = (el) => {
        const out = []
        for (; el; el = above(el)) out.push(el)
        return out
    }

    // The largest part of the page that scrolls by itself and is not covered by something else.
    const mainArea = () => {
        const found = []
        const walk = (scope) => {
            for (const el of scope.querySelectorAll('*')) {
                if (el.shadowRoot) walk(el.shadowRoot)
                if (el.scrollHeight <= el.clientHeight + SLACK || el.clientHeight < 80 || isRoot(el) || !scrollsDown(el)) continue
                const r = el.getBoundingClientRect()
                const left = Math.max(r.left, 0)
                const top = Math.max(r.top, 0)
                const w = Math.min(r.right, innerWidth) - left
                const h = Math.min(r.bottom, innerHeight) - top
                if (w <= 0 || h <= 0 || w * h < innerWidth * innerHeight * 0.15) continue
                found.push({ el, size: w * h, x: Math.round(left + w / 2), y: Math.round(top + h / 2) })
            }
        }
        walk(document)
        found.sort((a, b) => b.size - a.size)
        return found.find((f) => chain(hit(f.x, f.y).el).includes(f.el))
    }

    if (what === 'view') {
        const view = measure(rootOf(document))
        const area = mainArea()
        if (area) view.area = { ...measure(area.el), at: { x: area.x, y: area.y } }
        return view
    }
    if (what === 'before') {
        const { el, blind } = hit(px, py)
        const parts = chain(el)
        const root = rootOf(document)
        if (!parts.includes(root)) parts.push(root)
        globalThis.__vzScroll = {
            blind,
            parts: parts.filter((p) => scrollsDown(p) || scrollsAcross(p)).map((p) => ({ el: p, x: p.scrollLeft, y: p.scrollTop })),
        }
        return true
    }
    // after
    const kept = globalThis.__vzScroll
    delete globalThis.__vzScroll
    if (!kept) return null
    const moved = kept.parts.find((p) => Math.abs(p.el.scrollLeft - p.x) >= 1 || Math.abs(p.el.scrollTop - p.y) >= 1)
    if (!moved && kept.blind) return null
    const part = (moved || kept.parts[0])?.el || rootOf(document)
    return { moved: !!moved, ...measure(part) }
}
