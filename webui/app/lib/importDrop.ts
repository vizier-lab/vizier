import { useEffect, useRef } from 'react'
import { create } from 'zustand'
import { GONE_MS } from './useFileDrop'
import { watchOwnDrags } from './ownDrags'

type Point = { x: number; y: number }

type ImportDrop = {
    /** Files held over a place that imports them. */
    held: (Point & { over: 'rail' | 'page'; /** The page's panel, to draw the drop area on; absent where that would hide something. */ cover?: HTMLElement }) | null
    /** Where a file was just let go of, until its card has reached the import page. */
    landing: Point | null
}

export const useImportDrop = create<ImportDrop>()(() => ({ held: null, landing: null }))

/** On whatever takes files itself: the message box's panel, the box for a background picture. */
export const TAKES_FILES = 'data-takes-files'
/** On the rail. */
export const IMPORTS = 'data-imports'

const NAMED = /(\.vz|(^|\.)vizierfile)$/i

/** The one to import: the first that is named as an agent's file, or the first, to be told what is wrong with it. */
export const agentFileOf = (files: File[]): File | undefined => files.find((f) => NAMED.test(f.name)) ?? files[0]

/**
 * An agent's file let go of over a page with a message box, which would attach it: only its name,
 * known at the drop, tells it from any other. Among other files it is one of the attachments.
 */
export const agentFileForBox = (target: Element | null, files: File[], may: boolean): File | undefined =>
    may && files.length === 1 && NAMED.test(files[0].name) && target?.closest(`[${TAKES_FILES}]`)?.matches('[data-inset], main') ? files[0] : undefined

/**
 * What a file held over `target` would do. A page with a message box attaches files, which the box
 * sees to; every other page imports, and so does the rail. `null`: it is somebody else's.
 */
export function placeOf(target: Element | null, may: boolean, railOnly: boolean): { over: 'rail' | 'page'; cover?: HTMLElement } | 'nowhere' | null {
    if (target?.closest(`[${TAKES_FILES}], input[type=file]`)) return null
    if (!may || !target || target.closest('dialog')) return 'nowhere'
    if (target.closest(`[${IMPORTS}]`)) return { over: 'rail' }
    const main = target.closest('main')
    // Its panels, or on a phone, where there are none, the whole page.
    const panel = target.closest<HTMLElement>('[data-inset]') ?? (main && !main.querySelector('[data-inset]') ? main : null)
    // A panel beside the message box's is part of the same page.
    if (railOnly || !panel || main?.matches(`[${TAKES_FILES}]`) || main?.querySelector(`[data-inset][${TAKES_FILES}]`)) return 'nowhere'
    return { over: 'page', cover: panel.querySelector(`[${TAKES_FILES}]`) ? undefined : panel }
}

/**
 * Takes an agent's file dropped on the rail or on a page, before a message box there can. Files let go of
 * anywhere else in the app do nothing: a browser would leave the app to open them.
 */
export function useImportDrops(may: boolean, railOnly: boolean, onFile: (file: File) => void) {
    const now = useRef({ may, railOnly, onFile })
    now.current = { may, railOnly, onFile }
    useEffect(() => {
        const own = watchOwnDrags()
        let timer: ReturnType<typeof setTimeout> | undefined
        const leave = () => {
            clearTimeout(timer)
            if (useImportDrop.getState().held) useImportDrop.setState({ held: null })
        }
        const place = (e: DragEvent) => {
            if (own.ours() || !e.dataTransfer?.types.includes('Files')) return null
            return placeOf(e.target instanceof Element ? e.target : null, now.current.may, now.current.railOnly)
        }
        const over = (e: DragEvent) => {
            const at = place(e)
            if (at === null || at === 'nowhere') {
                leave()
                if (at && e.dataTransfer) {
                    e.preventDefault()
                    e.dataTransfer.dropEffect = 'none'
                }
                return
            }
            e.preventDefault()
            useImportDrop.setState({ held: { ...at, x: e.clientX, y: e.clientY } })
            clearTimeout(timer)
            timer = setTimeout(leave, GONE_MS)
        }
        const out = (e: DragEvent) => {
            // Out of the window. Safari doesn't say where the files went: then the silence tells.
            if (!e.relatedTarget && (e.clientX <= 0 || e.clientY <= 0 || e.clientX >= window.innerWidth || e.clientY >= window.innerHeight)) leave()
        }
        const drop = (e: DragEvent) => {
            const at = place(e)
            leave()
            const files = Array.from(e.dataTransfer?.files ?? [])
            const boxed = at === null && !own.ours() ? agentFileForBox(e.target instanceof Element ? e.target : null, files, now.current.may) : undefined
            if (at === null && !boxed) return
            e.preventDefault()
            if (boxed) e.stopPropagation()
            const file = boxed ?? agentFileOf(files)
            if (at === 'nowhere' || !file) return
            useImportDrop.setState({ landing: { x: e.clientX, y: e.clientY } })
            now.current.onFile(file)
        }
        document.addEventListener('dragenter', over)
        document.addEventListener('dragover', over)
        document.addEventListener('dragleave', out)
        // On the way down, ahead of the message box.
        document.addEventListener('drop', drop, true)
        return () => {
            leave()
            own.stop()
            document.removeEventListener('dragenter', over)
            document.removeEventListener('dragover', over)
            document.removeEventListener('dragleave', out)
            document.removeEventListener('drop', drop, true)
        }
    }, [])
}
