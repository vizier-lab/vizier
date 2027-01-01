import { useEffect } from 'react'
import { scopeKey } from '../../../lib/projects'
import { useProjects } from '../../../stores/projects'
import { useWorkspace } from '../workspace'

/** Scrolls the document and nothing around it: `scrollIntoView` would move the panel it is in as well. */
function reveal(place: Element, center: boolean) {
    let box = place.parentElement
    while (box && !/auto|scroll/.test(getComputedStyle(box).overflowY)) box = box.parentElement
    if (!box) return
    const [at, around] = [place.getBoundingClientRect(), box.getBoundingClientRect()]
    box.scrollTop += at.top - around.top - (center ? Math.max(0, (around.height - at.height) / 2) : 8)
}

/** Brings the place that was asked for into view, once the document is there. */
export function usePoint(path: string, there: boolean, onRequirement?: (id: string) => void) {
    const { scope } = useWorkspace()
    const point = useProjects((s) => s.pointAt[scopeKey(scope)])
    const wanted = point?.path === path ? point : undefined
    useEffect(() => {
        if (!there || !wanted) return
        const { requirement, heading } = wanted
        if (requirement) onRequirement?.(requirement)
        const found = requirement ? `[data-requirement="${CSS.escape(requirement)}"]` : heading ? `[data-heading="${CSS.escape(heading)}"]` : null
        // After what it unfolds is drawn.
        const frame = requestAnimationFrame(() => {
            const place = found && document.querySelector(found)
            // A decision is long once open: its top is what to see.
            if (place) reveal(place, !!requirement && !requirement.startsWith('AD'))
        })
        return () => cancelAnimationFrame(frame)
    }, [there, wanted?.at]) // eslint-disable-line react-hooks/exhaustive-deps
}
