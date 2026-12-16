import { createContext, useCallback, useMemo, useState } from 'react'

/**
 * The inset the shell opens beside a page. A page asks for it with a label and draws into `host`
 * through a portal (`SidePanel`), so what is in it stays the page's own: its state, its context,
 * and gone when the page is.
 */
export type SideInset = {
    host: HTMLElement | null
    claim: (id: string, label: string) => void
    release: (id: string) => void
}

/** Null where nothing can open beside the page: a phone, and outside the shell. */
export const SideInsetContext = createContext<SideInset | null>(null)

/** The shell's half: who has the inset now, and the element it is drawn in. */
export function useSideInset() {
    const [held, setHeld] = useState<{ id: string; label: string } | null>(null)
    const [host, setHost] = useState<HTMLElement | null>(null)
    const claim = useCallback((id: string, label: string) => setHeld({ id, label }), [])
    // Only its holder lets go of it: a page may have asked for it before the last one left.
    const release = useCallback((id: string) => setHeld((now) => (now?.id === id ? null : now)), [])
    const slot = useMemo<SideInset>(() => ({ host, claim, release }), [host, claim, release])
    return { label: held?.label, setHost, slot }
}
