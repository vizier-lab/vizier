// The "⋯" at the end of an app's header (spec 072 frame P): what its owner may do with the app
// itself. A draft has no data to show yet.

import { Floating, IconButton, Menu, MenuDivider, MenuItem, useDismiss } from '@vizier/design'
import { useEffect, useRef, useState } from 'react'

type Props = {
    draft: boolean
    onRename: () => void
    onData: () => void
    onRemove: () => void
}

export function AppMenu({ draft, onRename, onData, onRemove }: Props) {
    const [open, setOpen] = useState(false)
    const anchor = useRef<HTMLSpanElement>(null)
    const panel = useRef<HTMLDivElement>(null)

    const close = () => {
        // The keyboard goes back to the button when it was inside the menu.
        if (panel.current?.contains(document.activeElement)) anchor.current?.querySelector('button')?.focus()
        setOpen(false)
    }
    useDismiss(open, close, panel, anchor)

    useEffect(() => {
        if (!open) return
        const frame = requestAnimationFrame(() => panel.current?.querySelector<HTMLElement>('[role="menuitem"]')?.focus())
        return () => cancelAnimationFrame(frame)
    }, [open])

    const choose = (act: () => void) => () => {
        close()
        act()
    }

    return (
        <>
            <span ref={anchor} className="inline-flex">
                <IconButton
                    variant="ghost"
                    icon="more"
                    aria-label="App menu"
                    aria-haspopup="menu"
                    aria-expanded={open}
                    selected={open}
                    onClick={() => setOpen((o) => !o)}
                />
            </span>
            {open && (
                <Floating anchor={anchor} align="end" width={252}>
                    <div ref={panel}>
                        <Menu aria-label="App" onKeyDown={(e) => e.key === 'Tab' && close()}>
                            <MenuItem icon="pencil" label="Rename" onClick={choose(onRename)} />
                            {!draft && <MenuItem icon="database" label="Data" onClick={choose(onData)} />}
                            <MenuDivider />
                            <MenuItem icon="trash" label="Remove app" tone="danger" onClick={choose(onRemove)} />
                        </Menu>
                    </div>
                </Floating>
            )}
        </>
    )
}
