import { BackdropPanel, type BackdropPage } from '@vizier/design'
import { useMemo, type ReactNode } from 'react'
import { useShallow } from 'zustand/react/shallow'
import { backdropOf, useBackground } from '../../stores/background'

type Props = {
    page: BackdropPage
    narrow?: boolean
    /** A chat that belongs to something else on screen, such as an app, keeps the plain page. */
    plain?: boolean
    children: ReactNode
}

/** A page with the person's background behind it, where they want one. */
export function PageBackdrop({ page, narrow, plain, children }: Props) {
    const { where, ...background } = useBackground(
        useShallow(({ shown, picture, where, dots, strength, play, x, y, src, file }) => ({ shown, picture, where, dots, strength, play, x, y, src, file }))
    )
    const { shown, picture, dots, strength, play, x, y, src, file } = background
    const backdrop = useMemo(() => backdropOf({ shown, picture, dots, strength, play, x, y, src, file }), [shown, picture, dots, strength, play, x, y, src, file])
    return (
        <BackdropPanel page={page} narrow={narrow} backdrop={plain || (where === 'home' && page !== 'home') ? null : backdrop}>
            {children}
        </BackdropPanel>
    )
}
