// The browser the person is driving, shown inside the app. The panel is only a frame: the shell
// lays the real browser window over its box, so this follows the box and says where it is.

import { BrowserPanel, Modal } from '@vizier/design'
import { useEffect, useState } from 'react'
import { transport, type BrowserKey } from '../../../api/transport'
import { followArea } from '../../../lib/browser/area'

export function DockedBrowser({ browserKey, open, host, path, onHandBack, onHide }: {
    browserKey: BrowserKey
    open: boolean
    host: string
    path?: string
    onHandBack: () => void
    onHide: () => void
}) {
    // State, not a ref: the dialog mounts the box a moment after it opens.
    const [box, setBox] = useState<HTMLDivElement | null>(null)
    const { agentId, topicId } = browserKey

    useEffect(() => {
        const browser = transport.desktop?.browser
        if (!open || !box || !browser) return
        const key = { agentId, topicId }
        const stop = followArea(box, (area) => void browser.dock(key, area))
        return () => {
            stop()
            void browser.undock(key)
        }
    }, [open, box, agentId, topicId])

    return (
        <Modal open={open} onClose={onHide} label="The browser you are driving">
            <BrowserPanel host={host} path={path} viewportRef={setBox} onHandBack={onHandBack} onHide={onHide} />
        </Modal>
    )
}
