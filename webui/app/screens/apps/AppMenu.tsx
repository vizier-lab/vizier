// The "⋯" of an app's chip (spec 072 frame P): the app's identity and what its owner may do
// with the app itself. A draft has no data or versions to show yet.

import { Floating, Icon, IconButton, Menu, MenuDivider, MenuItem, iconNames, type IconName, useDismiss } from '@vizier/design'
import { useEffect, useRef, useState, type ReactNode, type RefObject } from 'react'

type Props = {
    name: string
    icon?: string | null
    picture?: string | null
    subline: string
    version: number
    draft: boolean
    locked: boolean
    /** The trigger's wrapper, also used to anchor the versions popover. */
    anchorRef: RefObject<HTMLSpanElement | null>
    /** Called as the menu opens, so another popover on the same trigger can close. */
    onOpen?: () => void
    onRename: () => void
    onVersions: () => void
    onData: () => void
    onDuplicate: () => void
    onExport: () => void
    onLock: () => void
    onRemove: () => void
    /** What opens the menu in place of the "⋯" button, such as the top of the app's sidebar. */
    trigger?: (menu: { open: boolean; toggle: () => void }) => ReactNode
}

export function AppMenu({
    name,
    icon,
    picture,
    subline,
    version,
    draft,
    locked,
    anchorRef,
    onOpen,
    onRename,
    onVersions,
    onData,
    onDuplicate,
    onExport,
    onLock,
    onRemove,
    trigger,
}: Props) {
    const [open, setOpen] = useState(false)
    const panel = useRef<HTMLDivElement>(null)

    const close = () => {
        // The keyboard goes back to the button when it was inside the menu.
        if (panel.current?.contains(document.activeElement)) anchorRef.current?.querySelector('button')?.focus()
        setOpen(false)
    }
    useDismiss(open, close, panel, anchorRef)

    useEffect(() => {
        if (!open) return
        const frame = requestAnimationFrame(() => panel.current?.querySelector<HTMLElement>('[role="menuitem"]')?.focus())
        return () => cancelAnimationFrame(frame)
    }, [open])

    const toggle = () => {
        if (!open) onOpen?.()
        setOpen((o) => !o)
    }

    const choose = (act: () => void) => () => {
        close()
        act()
    }

    const known = iconNames.includes(icon as IconName)
    const initial = Array.from(name.trim())[0] ?? '?'

    return (
        <>
            <span ref={anchorRef} className={trigger ? 'flex w-full' : 'inline-flex'}>
                {trigger ? (
                    trigger({ open, toggle })
                ) : (
                    <IconButton
                        variant="ghost"
                        icon="more"
                        aria-label="App menu"
                        aria-haspopup="menu"
                        aria-expanded={open}
                        selected={open}
                        onClick={toggle}
                    />
                )}
            </span>
            {open && (
                <Floating anchor={anchorRef} align={trigger ? 'start' : 'end'} width={252}>
                    <div ref={panel}>
                        <Menu aria-label="App" onKeyDown={(e) => e.key === 'Tab' && close()}>
                            <div className="mb-4 flex items-center gap-10 border-b border-border px-8 pt-8 pb-10">
                                <span
                                    aria-hidden
                                    className={`grid size-28 shrink-0 place-items-center rounded-md ${
                                        draft ? 'border border-dashed border-border-strong text-muted' : 'bg-surface text-fg'
                                    }`}
                                >
                                    {picture ? (
                                        <img src={picture} alt="" className="size-full rounded-md object-cover" />
                                    ) : known ? (
                                        <Icon name={icon as IconName} size={15} />
                                    ) : (
                                        <span className="type-ui-medium uppercase">{initial}</span>
                                    )}
                                </span>
                                <div className="flex min-w-0 flex-1 flex-col gap-2">
                                    <span className="truncate type-ui-medium text-fg">{name}</span>
                                    <span className="truncate type-mono-xs text-faint">{subline}</span>
                                </div>
                            </div>
                            <MenuItem icon="pencil" label="Name and icon" onClick={choose(onRename)} />
                            {!draft && (
                                <MenuItem icon="history" label="Versions" meta={`v${version}`} onClick={choose(onVersions)} />
                            )}
                            {!draft && <MenuItem icon="database" label="Data" onClick={choose(onData)} />}
                            {!draft && (
                                <MenuItem icon="lock" label={locked ? 'Unlock app' : 'Lock app'} onClick={choose(onLock)} />
                            )}
                            {/* Reading it out changes nothing, so a locked app can be exported too. */}
                            {!draft && <MenuItem icon="copy" label="Duplicate" onClick={choose(onDuplicate)} />}
                            {!draft && <MenuItem icon="upload" label="Export app" onClick={choose(onExport)} />}
                            <MenuDivider />
                            <MenuItem icon="trash" label="Remove app" tone="danger" onClick={choose(onRemove)} />
                        </Menu>
                    </div>
                </Floating>
            )}
        </>
    )
}
