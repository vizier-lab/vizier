import { SidebarToggle, type SidebarToggleProps } from '@vizier/design'
import { createContext, useContext } from 'react'

/** The agent column's toggle, given by the shell to the page on screen; null where there is none to shut. */
export const SidebarToggleContext = createContext<SidebarToggleProps | null>(null)

/** The toggle for a page's title bar (`PageBar`'s `lead`), or nothing on a page with no agent column. */
export function useSidebarToggle() {
    const toggle = useContext(SidebarToggleContext)
    return toggle ? <SidebarToggle {...toggle} /> : undefined
}
