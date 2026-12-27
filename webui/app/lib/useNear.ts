import { useEffect, useState, type RefObject } from 'react'

/** Whether the element has come near the screen; true from then on. */
export function useNear(ref: RefObject<Element | null>): boolean {
    const [near, setNear] = useState(false)
    useEffect(() => {
        const el = ref.current
        if (near || !el) return
        if (typeof IntersectionObserver === 'undefined') return setNear(true)
        const seen = new IntersectionObserver((entries) => entries.some((e) => e.isIntersecting) && setNear(true), { rootMargin: '400px' })
        seen.observe(el)
        return () => seen.disconnect()
    }, [near, ref])
    return near
}
