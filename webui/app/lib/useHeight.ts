import { useEffect, useState, type RefCallback } from 'react'

/** An element's height as it changes; `first` until it is measured. Give the ref to the element. */
export function useHeight(first: number): [RefCallback<HTMLElement>, number] {
    const [el, setEl] = useState<HTMLElement | null>(null)
    const [height, setHeight] = useState(first)
    useEffect(() => {
        if (!el) return
        const ro = new ResizeObserver(() => setHeight(el.offsetHeight))
        ro.observe(el)
        return () => ro.disconnect()
    }, [el])
    return [setEl, height]
}
