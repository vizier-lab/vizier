import { BackdropPanel, type BackdropPage } from '@vizier/design'
import { useLayoutEffect, useMemo, type ReactNode } from 'react'
import { create } from 'zustand'
import { useShallow } from 'zustand/react/shallow'
import { backdropOf, useBackground } from '../../stores/background'

type Behind = { page: BackdropPage; narrow: boolean }

/** The page on screen that wants the background, if any, and what it was last drawn for. */
const useBehind = create<Behind & { owner: object | null }>()(() => ({ owner: null, page: 'chat', narrow: false }))

type Props = {
    /** Left out while it isn't known yet, which keeps the background as it is. */
    page?: BackdropPage
    narrow?: boolean
    /** A chat that belongs to something else on screen, such as an app, keeps the plain page. */
    plain?: boolean
    children: ReactNode
}

/** A page that has the person's background behind it, where they want one. `BackdropHost` draws it. */
export function PageBackdrop({ page, narrow = false, plain = false, children }: Props) {
    useLayoutEffect(() => {
        if (plain) return
        const owner = {}
        useBehind.setState({ owner, narrow, ...(page && { page }) })
        return () => {
            if (useBehind.getState().owner === owner) useBehind.setState({ owner: null })
        }
    }, [page, narrow, plain])
    return <div className="flex min-h-0 min-w-0 flex-1 flex-col">{children}</div>
}

/**
 * Draws the background around the pages rather than in one. Switching agents builds the chat page
 * anew, and a picture would be loaded and fitted again each time, which shows as a flicker.
 */
export function BackdropHost({ children }: { children: ReactNode }) {
    const { page, narrow, wanted } = useBehind(useShallow(({ owner, page, narrow }) => ({ page, narrow, wanted: !!owner })))
    const { where, ...background } = useBackground(
        useShallow(({ shown, picture, where, dots, strength, play, x, y, src, file }) => ({ shown, picture, where, dots, strength, play, x, y, src, file }))
    )
    const { shown, picture, dots, strength, play, x, y, src, file } = background
    const backdrop = useMemo(() => backdropOf({ shown, picture, dots, strength, play, x, y, src, file }), [shown, picture, dots, strength, play, x, y, src, file])
    return (
        <BackdropPanel page={page} narrow={narrow} backdrop={!wanted || (where === 'home' && page !== 'home') ? null : backdrop}>
            {children}
        </BackdropPanel>
    )
}
