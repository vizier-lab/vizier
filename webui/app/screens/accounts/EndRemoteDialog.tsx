import { Dialog } from '@vizier/design'
import { useRef } from 'react'
import { useEnding } from '../../stores/ending'

/** The question before anything that ends remote mode while other devices use this computer. */
export function EndRemoteDialog() {
    const { asking, answer } = useEnding()
    // Kept while the dialog closes, so its words don't vanish before it does.
    const words = useRef(asking)
    if (asking) words.current = asking
    return (
        <Dialog
            open={!!asking}
            title={words.current?.title ?? ''}
            message={words.current?.message}
            confirmLabel={words.current?.confirm ?? ''}
            onConfirm={() => answer(true)}
            onCancel={() => answer(false)}
        />
    )
}
