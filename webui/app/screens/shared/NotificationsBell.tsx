import { IconButton } from '@vizier/design'
import { useCallback } from 'react'
import { entryLabel } from '../../lib/notifications'
import { useMobile } from '../../lib/useMobile'
import { useNotifications } from '../../stores/notifications'

/**
 * The notification bell in a page header, with the unread count as a badge. The popup hangs from
 * this control, which is its anchor and also closes it. The accessible name says the count in words.
 */
export function NotificationsBell() {
    const unread = useNotifications((s) => s.counts.unread)
    const open = useNotifications((s) => s.open)
    const togglePanel = useNotifications((s) => s.togglePanel)
    const setAnchor = useNotifications((s) => s.setAnchor)
    // The newest bell on screen is the anchor; one that unmounts only clears what is its own.
    const anchorRef = useCallback(
        (el: HTMLSpanElement | null) => {
            if (el) setAnchor(el)
            else if (useNotifications.getState().anchor?.isConnected === false) setAnchor(null)
        },
        [setAnchor]
    )
    // A phone's top bar gives every control a thumb's 44px.
    const mobile = useMobile()

    return (
        <span ref={anchorRef} className="inline-flex">
            <IconButton
                variant="ghost"
                size={mobile ? 'lg' : 'md'}
                icon="bell"
                count={unread}
                selected={open}
                aria-label={entryLabel(unread)}
                aria-expanded={open}
                aria-haspopup="dialog"
                onClick={togglePanel}
            />
        </span>
    )
}
