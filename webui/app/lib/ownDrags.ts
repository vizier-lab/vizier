/**
 * Tells what is dragged out of the page from what comes from outside: a picture dragged out of the
 * page counts as a file too, and must not come back as one.
 */
export function watchOwnDrags(): { ours: () => boolean; stop: () => void } {
    let ours = false
    const end = () => void (ours = false)
    const start = () => {
        ours = true
        // `dragend` never comes when what was dragged has left the page; the mouse only moves again after a drag.
        document.addEventListener('mousemove', end, { once: true })
    }
    document.addEventListener('dragstart', start)
    document.addEventListener('dragend', end)
    return {
        ours: () => ours,
        stop: () => {
            document.removeEventListener('dragstart', start)
            document.removeEventListener('dragend', end)
            document.removeEventListener('mousemove', end)
        },
    }
}
