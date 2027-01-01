import { useEffect, useState } from 'react'
import { scopeKey } from '../../../lib/projects'
import { useProjects } from '../../../stores/projects'
import { useWorkspace } from '../workspace'

/** Scrolls the document and nothing around it: `scrollIntoView` would move the panel it is in as well. */
function reveal(place: Element, center: boolean) {
    let box = place.parentElement
    while (box && !/auto|scroll/.test(getComputedStyle(box).overflowY)) box = box.parentElement
    if (!box) return
    const [at, around] = [place.getBoundingClientRect(), box.getBoundingClientRect()]
    // The message box lies over the foot of the page.
    const seen = around.height - (parseFloat(getComputedStyle(box).getPropertyValue('--surface-bottom')) || 0)
    box.scrollTop += at.top - around.top - (center ? Math.max(8, (seen - at.height) / 2) : 8)
}

/** Brings the place that was asked for into view, once the document is there. */
export function usePoint(path: string, there: boolean, onRequirement?: (id: string) => void) {
    const { scope } = useWorkspace()
    const point = useProjects((s) => s.pointAt[scopeKey(scope)])
    const wanted = point?.path === path ? point : undefined
    const [aim, setAim] = useState<typeof wanted>()
    useEffect(() => {
        if (!there || !wanted) return
        if (wanted.requirement) onRequirement?.(wanted.requirement)
        setAim(wanted)
    }, [there, wanted?.at]) // eslint-disable-line react-hooks/exhaustive-deps
    // Drawn together with what it unfolds, and with what that folds above it.
    useEffect(() => {
        if (!aim || aim.path !== path) return
        const { requirement, heading } = aim
        const found = requirement ? `[data-requirement="${CSS.escape(requirement)}"]` : heading ? `[data-heading="${CSS.escape(heading)}"]` : null
        const place = found && document.querySelector(found)
        // A decision is long once open: its top is what to see.
        if (place) reveal(place, !!requirement && !requirement.startsWith('AD'))
    }, [aim]) // eslint-disable-line react-hooks/exhaustive-deps
}
