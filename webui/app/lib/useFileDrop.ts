import { useEffect, useRef, useState, type RefObject } from 'react'

/** Browsers repeat `dragover` while files are held still (350ms at the slowest), so a longer silence means they left. */
const GONE_MS = 500

/**
 * Takes files dropped anywhere in the panel `from` is in, not only on `from`. Returns whether files
 * are over it, and the panel, to draw the drop area on. `own` keeps it to `from` itself.
 */
export function useFileDrop(from: RefObject<HTMLElement | null>, onFiles: (files: File[]) => void, own = false) {
    const [area, setArea] = useState<HTMLElement | null>(null)
    const [over, setOver] = useState(false)
    const take = useRef(onFiles)
    take.current = onFiles

    useEffect(() => {
        const el = (!own && from.current?.closest<HTMLElement>('dialog, [data-inset], main')) || from.current
        setArea(el)
        if (!el) return
        let timer: ReturnType<typeof setTimeout> | undefined
        // A picture dragged out of the page counts as a file too, and must not come back as one.
        let ours = false
        const end = () => void (ours = false)
        const start = () => {
            ours = true
            // `dragend` never comes when what was dragged has left the page; the mouse only moves again after a drag.
            document.addEventListener('mousemove', end, { once: true })
        }
        const leave = () => {
            clearTimeout(timer)
            setOver(false)
        }
        const files = (e: DragEvent) => {
            if (ours || !e.dataTransfer?.types.includes('Files')) return false
            // A dialog open over the panel is not the panel.
            const dialog = (e.target as Element | null)?.closest?.('dialog')
            return !dialog || dialog.contains(el)
        }
        const onOver = (e: DragEvent) => {
            if (!files(e)) return
            e.preventDefault()
            setOver(true)
            clearTimeout(timer)
            timer = setTimeout(leave, GONE_MS)
        }
        // Safari doesn't say where the files went: then the silence tells.
        const onLeave = (e: DragEvent) => {
            if (e.relatedTarget && !el.contains(e.relatedTarget as Node)) leave()
        }
        const onDrop = (e: DragEvent) => {
            if (!files(e)) return
            e.preventDefault()
            leave()
            const dropped = Array.from(e.dataTransfer!.files)
            if (dropped.length) take.current(dropped)
        }
        document.addEventListener('dragstart', start)
        document.addEventListener('dragend', end)
        el.addEventListener('dragenter', onOver)
        el.addEventListener('dragover', onOver)
        el.addEventListener('dragleave', onLeave)
        el.addEventListener('drop', onDrop)
        return () => {
            leave()
            document.removeEventListener('dragstart', start)
            document.removeEventListener('dragend', end)
            document.removeEventListener('mousemove', end)
            el.removeEventListener('dragenter', onOver)
            el.removeEventListener('dragover', onOver)
            el.removeEventListener('dragleave', onLeave)
            el.removeEventListener('drop', onDrop)
        }
    }, [from, own])

    return { over, area }
}
